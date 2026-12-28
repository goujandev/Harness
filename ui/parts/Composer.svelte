<script lang="ts">
  import { app, effortName, img } from '../lib/app.svelte';
  import Approval from './Approval.svelte';
  import Icon from './Icon.svelte';
  import Menu from './Menu.svelte';
  let ta = $state<HTMLTextAreaElement>(), hits = $state<string[]>([]), at = $state(-1), sel = $state(0), busy = $state(0), steps = $state(true);
  const d = $derived(app.draft);
  const blind = $derived(d.images.length > 0 && !app.model?.images && !app.settings.vision_model);
  const ready = $derived((d.text.trim() || d.images.length || d.files.length) && !blind && !busy && app.hasKey);
  const asks = $derived(app.live?.asks ?? []);
  const list = $derived(app.live?.steps ?? []);

  async function image(b: Blob) { busy++; try { const r = await app.do<{ id: string }>('add_image', new Uint8Array(await b.arrayBuffer()) as any); if (r) app.draft.images.push(r.id); } finally { busy--; } }
  function paste(e: ClipboardEvent) {
    const pics = [...(e.clipboardData?.items ?? [])].filter((i) => i.kind === 'file' && i.type.startsWith('image/')).map((i) => i.getAsFile()!);
    if (pics.length) { e.preventDefault(); pics.forEach(image); return; }
    const t = e.clipboardData?.getData('text/plain') ?? '';
    // A large paste becomes an attachment instead of filling the box.
    if (t.length > 5000 || t.split('\n').length > 80) { e.preventDefault(); app.draft.files.push({ name: `Pasted text ${app.draft.files.length + 1}`, text: t }); }
  }
  async function look() {
    const upto = ta!.value.slice(0, ta!.selectionStart), m = /(?:^|\s)@([^\s@]*)$/.exec(upto);
    if (!m || !app.folder) { at = -1; return; }
    const pos = upto.length - m[1].length - 1;
    const r = (await app.do<string[]>('find_files', { folder: app.folder, query: m[1] })) ?? [];
    at = r.length ? pos : -1; hits = r; sel = 0;
  }
  async function choose(path: string) {
    const end = ta!.selectionStart;
    app.draft.text = d.text.slice(0, at) + path + ' ' + d.text.slice(end);
    at = -1;
    app.add([await app.do('add_project_file', { folder: app.folder, path })].filter(Boolean));
    ta!.focus();
  }
  function key(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (at >= 0) {
      if (e.key === 'ArrowDown') sel = (sel + 1) % hits.length; else if (e.key === 'ArrowUp') sel = (sel - 1 + hits.length) % hits.length;
      else if (e.key === 'Enter' || e.key === 'Tab') void choose(hits[sel]); else if (e.key === 'Escape') { at = -1; e.stopPropagation(); } else return;
      e.preventDefault(); return;
    }
    if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); if (ready) void app.send(); }
    else if (e.key === 'Escape' && d.editing !== null) { app.draft = { text: '', images: [], files: [], plan: false, editing: null }; e.stopPropagation(); }
  }
</script>
<div class="dock">
  {#if list.length}
    <div class="steps"><button class="quiet" aria-expanded={steps} onclick={() => (steps = !steps)}><span class="num">{list.filter((s) => s.status === 'done').length} of {list.length}</span><span class="clip">{list.find((s) => s.status === 'doing')?.text ?? 'Steps'}</span></button>
      {#if steps}<ul>{#each list as s}<li class={s.status}><span class="mark">{#if s.status === 'done'}<Icon name="check" size={12} />{/if}</span><span class="clip">{s.text}</span></li>{/each}</ul>{/if}</div>
  {/if}
  {#if asks.length}{#key asks[0].id}<Approval ask={asks[0]} />{/key}{/if}
  {#if !app.hasKey}<div class="bar"><span class="grow">Add an API key for this model to start.</span><button class="btn primary" onclick={() => { app.section = 'models'; app.overlay = 'settings'; }}>Add key</button></div>
  {:else if !app.online}<div class="bar"><span class="grow">You’re offline. Tasks will wait and retry briefly, then stop.</span></div>{/if}
  {#if blind}<div class="bar"><span class="grow">{app.model.label} can’t see images. Remove them, switch model, or pick a vision model to describe them.</span><button class="btn" onclick={() => { app.section = 'models'; app.overlay = 'settings'; }}>Choose vision model</button></div>{/if}
  <div class="box">
    {#if at >= 0}<div class="hits" role="listbox" aria-label="Files">{#each hits as h, i}<button role="option" aria-selected={i === sel} onpointerdown={(e) => { e.preventDefault(); void choose(h); }}><span class="clip mono">{h}</span></button>{/each}</div>{/if}
    {#if d.editing !== null}<div class="editing"><span class="grow">Editing an earlier message. Sending replaces everything after it.</span><button class="quiet" onclick={() => (app.draft = { text: '', images: [], files: [], plan: false, editing: null })}>Cancel</button></div>{/if}
    {#if d.images.length || d.files.length || busy}
      <div class="att">
        {#each d.images as id, i (id)}<div class="thumb"><button class="view" onclick={() => (app.panel = { kind: 'image', id })} aria-label="View image"><img src={img(id)} alt="To send" /></button><button class="rm" aria-label="Remove image" onclick={() => app.draft.images.splice(i, 1)}><Icon name="x" size={11} /></button></div>{/each}
        {#if busy}<div class="thumb wait"></div>{/if}
        {#each d.files as f, i}<details class="file"><summary><Icon name="doc" size={14} /><span class="clip">{f.name}</span><span class="faint">{f.text.split('\n').length} lines</span><button class="rm2" aria-label="Remove {f.name}" onclick={(e) => { e.preventDefault(); app.draft.files.splice(i, 1); }}><Icon name="x" size={11} /></button></summary><pre class="mono">{f.text.slice(0, 20000)}</pre></details>{/each}
      </div>
    {/if}
    <textarea id="composer" bind:this={ta} bind:value={app.draft.text} rows="1" onpaste={paste} oninput={look} onkeydown={key} onblur={() => (at = -1)} aria-label="Message" placeholder={app.running ? 'Add a message. It’s picked up at the next step.' : d.plan ? 'Describe what to plan' : 'Describe a task, or type @ to add a file'}></textarea>
    <div class="row foot">
      <button class="quiet icon" title="Attach images or files" aria-label="Attach images or files" onclick={async () => app.add(await app.do('pick_files'))}><Icon name="clip" /></button>
      <button class="quiet" class:on={d.plan} aria-pressed={d.plan} title="Plan first: read-only until you approve" onclick={() => (app.draft.plan = !d.plan)}>Plan</button>
      {#if app.chatId}<button class="quiet" class:on={app.autoEdits} aria-pressed={app.autoEdits} title="Apply edits without asking, this session only. Commands always ask." onclick={() => app.setAuto(!app.autoEdits)}>Auto-approve edits</button>{/if}
      <span class="grow"></span>
      <Menu up right label="Model" items={app.settings.models.map((m) => ({ label: m.label || m.id, hint: m.images ? undefined : 'Text only', on: m.id === app.modelId, run: () => app.setModel(m.id, app.effort) }))}><span class="clip name">{app.model?.label || app.model?.id}</span></Menu>
      {#if app.model?.efforts.length}<Menu up right label="Reasoning effort" items={app.model.efforts.map((e) => ({ label: effortName(e), on: e === app.effort, run: () => app.setModel(app.modelId, e) }))}>{effortName(app.effort)}</Menu>{/if}
      {#if app.running && !d.text.trim() && !d.images.length && !d.files.length}<button class="btn go" onclick={() => app.stop()} title="Stop (Ctrl+.)" aria-label="Stop"><span class="sq"></span></button>
      {:else}<button class="btn go" class:primary={!asks.length} disabled={!ready} onclick={() => app.send()} title="Send (Enter)" aria-label="Send"><Icon name="send" /></button>{/if}
    </div>
  </div>
</div>
<style>
  .name { max-width: 190px; }
  .dock { width: 100%; max-width: calc(var(--measure) + 2 * var(--s5)); margin: 0 auto; padding: 0 var(--s5) var(--s4); }
  .dock { container-type: inline-size; } @container (max-width: 560px) { .name { max-width: 84px; } .foot :global(.quiet) { padding-inline: 6px; } }
  .box { position: relative; border: 1.5px solid var(--line); border-radius: 18px; background: var(--surface); transition: border-color var(--fast); } .box:focus-within { border-color: var(--accent); }
  textarea { display: block; width: 100%; max-height: 40vh; min-height: 46px; padding: 12px 14px 4px; border: 0; background: none; font-size: var(--t-body); line-height: 1.55; resize: none; field-sizing: content; outline: none; }
  .foot { gap: 2px; padding: 4px 8px 8px; } .go { width: 36px; height: 34px; border-radius: 12px; margin-left: 6px; padding: 0; flex: none; } .sq { width: 10px; height: 10px; border-radius: 2px; background: currentColor; }
  .bar, .editing { display: flex; align-items: center; gap: var(--s3); color: var(--muted); } .bar { margin-bottom: var(--s2); padding: var(--s2) var(--s2) var(--s2) 14px; border: 1px solid var(--line); border-radius: var(--r3); background: var(--surface); min-height: 44px; } .editing { padding: 6px 6px 0 14px; color: var(--accent); }
  .att { display: flex; flex-wrap: wrap; gap: var(--s2); padding: 12px 14px 0; } .thumb { position: relative; width: 64px; height: 64px; } .view { width: 100%; height: 100%; padding: 0; border: 1px solid var(--line); border-radius: var(--r2); background: none; overflow: hidden; cursor: zoom-in; } .view img { display: block; width: 100%; height: 100%; object-fit: cover; } .wait { border-radius: var(--r2); background: var(--raised); }
  .rm { position: absolute; top: -6px; right: -6px; display: grid; place-items: center; width: 20px; height: 20px; padding: 0; border: 1px solid var(--line-strong); border-radius: 50%; background: var(--raised); } .rm:hover { background: var(--line-strong); }
  .file { max-width: 100%; } .file summary { display: flex; align-items: center; gap: 6px; max-width: 320px; height: 30px; padding: 0 4px 0 var(--s2); border: 1px solid var(--line); border-radius: var(--r2); list-style: none; } .file[open] { width: 100%; } .file pre { max-height: 200px; margin: 4px 0 0; padding: var(--s2); overflow: auto; border-radius: var(--r2); background: var(--bg); color: var(--muted); } .rm2 { display: grid; place-items: center; width: 22px; height: 22px; padding: 0; border: 0; border-radius: var(--r1); background: none; color: var(--faint); } .rm2:hover { background: var(--line); color: var(--text); }
  .hits { position: absolute; z-index: 20; left: 0; right: 0; bottom: calc(100% + 6px); max-height: 260px; padding: 4px; overflow: auto; border: 1px solid var(--line-strong); border-radius: var(--r2); background: var(--raised); box-shadow: 0 8px 24px #0007; } .hits button { display: flex; width: 100%; min-height: 28px; align-items: center; padding: 0 var(--s2); border: 0; border-radius: var(--r1); background: none; text-align: left; } .hits [aria-selected='true'], .hits button:hover { background: var(--line); }
  .steps { margin-bottom: var(--s2); } .steps ul { max-height: 176px; margin: 0; padding: 0 var(--s2) var(--s1); overflow: auto; list-style: none; } li { display: flex; align-items: center; gap: var(--s2); height: 24px; color: var(--muted); } li.done { color: var(--faint); } li.doing { color: var(--text); } .mark { display: grid; place-items: center; width: 14px; height: 14px; border: 1px solid var(--line-strong); border-radius: 50%; flex: none; } .doing .mark { border: 4px solid var(--accent); } .done .mark { border-color: transparent; color: var(--good); }
</style>
