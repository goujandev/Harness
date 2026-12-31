<script lang="ts">
  import { tick } from 'svelte';
  import { ArrowUp, Check, ChevronDown, ChevronUp, ClipboardList, FileText, FolderOpen, LockKeyhole, Plus, Settings2, ShieldAlert, ShieldCheck, Square, X } from '@lucide/svelte';
  import { app, effortName, emptyDraft, img, type Attachment } from '../lib/app.svelte';
  import { providerLabel } from '../lib/models';
  import Approval from './Approval.svelte';
  import Dictation from './Dictation.svelte';
  import Menu from './Menu.svelte';
  import Meter from './Meter.svelte';
  import ModelLogo from './ModelLogo.svelte';
  import Recording from './Recording.svelte';

  let ta: HTMLTextAreaElement;
  let hits = $state<string[]>([]), at = $state(-1), sel = $state(0), busy = $state(0), steps = $state(false);
  let dictating = $state(false), lookup = 0, fileList = $state<HTMLElement>(null!);
  const d = $derived(app.draft);
  const blind = $derived(d.images.length > 0 && !app.model?.images && (!app.vision));
  const content = $derived(!!(d.text.trim() || d.images.length || d.files.length || d.videos?.length));
  const waiting = $derived(d.videos?.some(v => !v.duration));
  const silent = $derived(!app.model?.images && d.videos?.some(v => v.duration && !v.transcript));
  // A draft may have been saved while the local encoder was still working.
  $effect(() => {
    for (const clip of d.videos ?? []) if (!clip.duration && !app.videoStatus[clip.id]) void app.prepare(clip);
  });
  let mic = $state<ReturnType<typeof Dictation>>();
  const canSend = $derived(!blind && !busy && !waiting && !silent && !app.changingMode && !app.sending && !app.chatUnavailable);
  const ready = $derived(content && canSend && !dictating);
  const modes = [
    { id: 'ask', label: 'Ask', hint: 'Ask before edits and unsaved actions' },
    { id: 'smart', label: 'Smart Auto', hint: 'Allow routine reads and project additions' },
    { id: 'ai_review', label: 'AI Review', hint: 'Let a second model review eligible actions' },
    { id: 'edits', label: 'Auto edits', hint: 'Allow edits, including rewrites' },
    { id: 'full', label: 'Full Access', hint: 'Allow commands, installs, deletions and external tools without asking' },
  ] as const;
  const asks = $derived(app.chatUnavailable ? [] : app.live?.asks ?? []);
  const list = $derived(app.live?.steps ?? []);
  const items = $derived([
    ...app.models.map(m => ({ label: m.label, hint: providerLabel(app.settings.providers.find(p => p.id === m.provider)),
      model: m, on: m.id === app.modelId, run: () => app.setModel(m.id) })),
    { label: 'Manage connections', divide: true, icon: Settings2, run: () => app.settingsPage('models') },
  ]);

  $effect(() => {
    app.chatId; app.folder;
    at = -1; lookup++; steps = false;
  });
  async function image(b: Blob) {
    const target = d;
    busy++;
    try {
      const r = await app.do<{ id: string }>('add_image', new Uint8Array(await b.arrayBuffer()));
      if (r) { target.images.push(r.id); app.changed(); }
    } finally { busy--; }
  }
  async function attach() {
    const target = d;
    busy++;
    try { app.add(await app.do<Attachment[]>('pick_files'), target); } finally { busy--; }
    app.focus();
  }
  function paste(e: ClipboardEvent) {
    const pics = [...(e.clipboardData?.items ?? [])].filter(i => i.kind === 'file' && i.type.startsWith('image/')).map(i => i.getAsFile()!);
    if (pics.length) { e.preventDefault(); pics.forEach(image); return; }
    const t = e.clipboardData?.getData('text/plain') ?? '';
    if (t.length > 5000 || t.split('\n').length > 80) {
      e.preventDefault(); d.files.push({ name: 'Pasted text ' + (d.files.length + 1), text: t });
    }
  }
  async function look() {
    const n = ++lookup;
    const upto = ta.value.slice(0, ta.selectionStart), m = /(?:^|\s)@([^\s@]*)$/.exec(upto);
    if (!m || !app.folder) { at = -1; return; }
    const pos = upto.length - m[1].length - 1;
    const r = await app.do<string[]>('find_files', { folder: app.folder, query: m[1] }) ?? [];
    if (n !== lookup) return;
    at = r.length ? pos : -1; hits = r; sel = 0;
  }
  async function choose(path: string) {
    const target = d;
    const start = at, end = ta.selectionStart;
    ++lookup; at = -1; busy++;
    try {
      const result = await app.do<Attachment>('add_project_file', { folder: app.folder, path });
      if (!result) return;
      app.add([result], target);
      if (result.error) return;
      target.text = target.text.slice(0, start) + path + ' ' + target.text.slice(end);
      await tick();
      if (d === target) { ta.focus(); ta.setSelectionRange(start + path.length + 1, start + path.length + 1); }
    } finally { busy--; }
  }
  // Only send what was present at the arrow click. Keep subsequent typing,
  // attachments or a change of destination out of an automatic send.
  const sendContext = () => [d.text, d.editing, app.folder, app.chatId, app.modelId, app.effort, app.mode, d.plan,
    ...d.images, ...d.files, ...(d.videos ?? [])];
  let pending: { context: ReturnType<typeof sendContext>; start: number; end: number } | undefined;
  function sendDictation() {
    if (!canSend || !mic?.recording()) return;
    pending = { context: sendContext(), start: ta.selectionStart, end: ta.selectionEnd };
    mic.finishAndSend();
  }
  async function insertTranscript(text: string, send: boolean) {
    if (!text.trim()) return;
    const request = send ? pending : undefined;
    const context = sendContext();
    const unchanged = request && request.context.length === context.length && context.every((v, i) => v === request.context[i]);
    const sameText = request && d.text === request.context[0];
    const start = sameText ? request.start : ta.selectionStart;
    const end = sameText ? request.end : send ? start : ta.selectionEnd;
    const before = d.text.slice(0, start), after = d.text.slice(end);
    const insert = (before && !/\s$/.test(before) ? ' ' : '') + text.trim() + (after && !/^[\s.,!?]/.test(after) ? ' ' : '');
    const caret = before.length + insert.length;
    d.text = before + insert + after;
    if (unchanged && canSend) { void app.send(); return; }
    if (send) app.say('Draft updated. Review your dictation before sending.');
    await tick(); ta.focus(); ta.setSelectionRange(caret, caret);
  }
  function key(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (at >= 0) {
      if (e.key === 'ArrowDown') sel = (sel + 1) % hits.length;
      else if (e.key === 'ArrowUp') sel = (sel - 1 + hits.length) % hits.length;
      else if (e.key === 'Enter' || e.key === 'Tab') void choose(hits[sel]);
      else if (e.key === 'Escape') { at = -1; e.stopPropagation(); }
      else return;
      fileList?.children[sel]?.scrollIntoView({ block: 'nearest' });
      e.preventDefault(); return;
    }
    if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); if (ready) void app.send(); }
    else if (e.key === 'Escape' && d.editing !== null) { app.draft = emptyDraft(); e.stopPropagation(); }
  }
</script>

<div class={['dock', { pending: asks.length, dictating }]}>
  {#if list.length && !asks.length}
    <div class="steps">
      <button class="quiet" aria-expanded={steps} onclick={() => (steps = !steps)}>
        {#if steps}<ChevronDown size={14} />{:else}<ChevronUp size={14} />{/if}
        <span class="num">{list.filter(s => s.status === 'done').length} of {list.length}</span>
        <span class="clip">{list.find(s => s.status === 'doing')?.text ?? 'Steps'}</span>
      </button>
      {#if steps}<ul>{#each list as s}
        <li class={s.status}><span class="mark">{#if s.status === 'done'}<Check size={12} />{/if}</span><span>{s.text}</span></li>
      {/each}</ul>{/if}
    </div>
  {/if}
  {#if asks.length}{#key app.chatId + '/' + asks[0].id}<Approval ask={asks[0]} />{/key}{/if}

  <div class="box">
    {#if at >= 0}
      <div class="hits sheet-glass" role="listbox" aria-label="Files" bind:this={fileList}>
        {#each hits as h, i}<button role="option" aria-selected={i === sel} onpointerdown={e => { e.preventDefault(); void choose(h); }}>
          <FileText size={13} /><span class="clip mono">{h}</span>
        </button>{/each}
      </div>
    {/if}
    <div class="fields">
      {#if d.editing !== null}
        <div class="notice"><span class="grow">Editing an earlier message will replace the replies after it.</span><button class="quiet" onclick={() => app.draft = emptyDraft()}>Cancel</button></div>
      {/if}
      {#if !app.available && content && !asks.length}
        <div class="notice"><span class="grow">{!app.hasKey && app.model ? 'Add an API key to use this model.' : 'Choose an enabled model to continue.'}</span>
          <button class="quiet" onclick={() => app.settingsPage('models')}>Connections</button></div>
      {:else if !app.online && content}<div class="notice">You’re offline. Remote requests may fail.</div>{/if}
      {#if blind}<div class="notice"><span class="grow">Choose an image-capable model or remove the attachment.</span><button class="quiet" onclick={() => app.settingsPage('models')}>Connections</button></div>{/if}
      {#if silent}<div class="notice">No speech detected. Choose a vision model to send the video frames.</div>{/if}
      {#if d.images.length || d.files.length || d.videos?.length || busy}
        <div class="att">
          {#each d.videos ?? [] as clip, index (clip.id)}<Recording {clip} {index}/>{/each}
          {#each d.images as id, i}
            <div class="thumb">
              <button class="view" onclick={() => app.panel = { kind: 'image', id }} aria-label="View image"><img src={img(id)} alt="To send" /></button>
              <button class="rm" aria-label="Remove image" onclick={() => d.images.splice(i, 1)}><X size={11} /></button>
            </div>
          {/each}
          {#if busy}<div class="thumb wait" aria-label="Attaching"></div>{/if}
          {#each d.files as f, i}
            <details class="file">
              <summary><FileText size={13} /><span class="clip">{f.name}</span><span class="faint">{f.text.includes('\n') ? f.text.split('\n').length + ' lines' : '1 line'}</span>
                <button class="rm2" aria-label={'Remove ' + f.name} onclick={e => { e.preventDefault(); d.files.splice(i, 1); }}><X size={12} /></button>
              </summary>
              <pre class="mono">{f.text.slice(0, 20000)}</pre>
            </details>
          {/each}
        </div>
      {/if}
      <textarea id="composer" bind:this={ta} bind:value={app.draft.text} rows="1" onpaste={paste} oninput={look} onkeydown={key}
        readonly={app.sending} onblur={() => { ++lookup; at = -1; }} aria-label="Message"
        placeholder={app.running ? 'Queue a message' : d.plan ? 'Describe what to plan' : 'Message Alloy'}></textarea>
    </div>
    <div class="controls">
      <button class="circle plus" title="Attach images, videos or files" aria-label="Attach images, videos or files" onclick={attach}><Plus size={19} /></button>
      {#if !app.folder}
        <button class="quiet" onclick={() => app.addFolder()}><FolderOpen size={14} />Open folder</button>
      {:else}
        <button class={['quiet', 'plan', { on: d.plan }]} aria-pressed={d.plan} aria-label="Plan" title="Plan first (read-only)" onclick={() => (d.plan = !d.plan)}>
          {#if d.plan}<LockKeyhole size={13} />{:else}<ClipboardList size={13} />{/if}<span>Plan</span>
        </button>
        <Menu up label="Permissions for this chat" class="mode" disabled={app.changingMode || app.sending || app.chatUnavailable}
          items={modes.map(m => ({ label: m.label, hint: m.hint, danger: m.id === 'full', divide: m.id === 'full', on: !app.chatUnavailable && app.mode === m.id, run: () => app.setMode(m.id) }))}>
          <span class={['mode-label', { on: !app.chatUnavailable && app.mode !== 'ask', full: app.mode === 'full' }]}>
            {#if app.mode === 'full'}<ShieldAlert size={14} />{:else}<ShieldCheck size={14} />{/if}<span>{app.chatUnavailable ? '—' : modes.find(m => app.mode === m.id)?.label}</span><ChevronDown size={11} /></span>
        </Menu>
      {/if}
      <span class="grow"></span>
      {#key app.draft}<Dictation bind:this={mic} ontext={insertTranscript} onbusy={v => { dictating = v; if (!v) pending = undefined; }} />{/key}
      {#if dictating}
        <button class="circle send" disabled={!canSend || !mic?.recording()} onclick={sendDictation} title="Transcribe and send" aria-label="Send"><ArrowUp size={19} /></button>
      {:else if app.running && !content}
        <button class="circle send stop" onclick={() => app.stop()} title="Stop (Ctrl+.)" aria-label="Stop"><Square size={12} fill="currentColor" /></button>
      {:else}
        <button class="circle send" disabled={!ready} onclick={() => app.send()} title={app.running ? 'Queue message (Enter)' : 'Send (Enter)'} aria-label="Send"><ArrowUp size={19} /></button>
      {/if}
    </div>
    <div class="footer">
      <Menu up label="Model" class="model" search="Find a model" {items} disabled={app.sending || app.chatUnavailable}>
        <ModelLogo model={app.model} size={19} /><span class="clip" title={app.model?.label}>{app.model?.label || 'Choose model'}</span><ChevronDown size={13} />
      </Menu>
      {#if app.model?.reasoning === 'thinking'}
        <i></i><button class="quiet thinking" aria-label="Thinking" aria-pressed={app.effort === 'on'} disabled={app.sending || app.chatUnavailable} onclick={() => app.setModel(app.modelId, app.effort === 'on' ? 'off' : 'on')}>
          Thinking <span class="switch"></span>
        </button>
      {:else if app.model?.reasoning === 'effort' && app.model.efforts.length}
        <i></i>
        <Menu up label="Reasoning effort" class="effort" disabled={app.sending || app.chatUnavailable}
          items={app.model.efforts.map(e => ({ label: effortName(e), on: e === app.effort, run: () => app.setModel(app.modelId, e) }))}>
          {effortName(app.effort)}<ChevronDown size={13} />
        </Menu>
      {/if}
      <span class="grow"></span>
      <Meter />
    </div>
  </div>
</div>

<style>
  .dock { position: relative; width: var(--thread-width); max-width: calc(100% - 24px); margin: 0 auto clamp(10px,.8vw,16px); flex-shrink: 0; container: composer / inline-size; }
  .box {
    position: relative; background: linear-gradient(137deg,#21272ec7,#14171be6 62%),#121517b8;
    backdrop-filter: blur(26px) saturate(.75); border: 1px solid transparent; border-radius: clamp(20px,1.58vw,31px);
    box-shadow: 0 4px 18px #00000029, 0 10px 52px #00000024; padding: 4px;
    transition: box-shadow var(--slow), border-color var(--slow);
  }
  .box::before { content: ''; pointer-events: none; position: absolute; inset: 4px; border: 1px solid #cce0f122; border-radius: calc(clamp(20px,1.58vw,31px) - 4px); }
  .box:has(textarea:focus) { box-shadow: 0 6px 26px #0003, 0 12px 40px #0002; }
  textarea {
    display: block; position: relative; padding: 10px 14px 5px; width: 100%; min-height: clamp(44px, 3.8vw, 73px); max-height: 31vh;
    font: 400 var(--t-body)/1.52 var(--display); background: transparent; border: 0; resize: none; field-sizing: content; outline: none;
    scrollbar-gutter: stable; overscroll-behavior: contain;
  }
  textarea::placeholder { color: #a4abb6; }
  .controls, .footer { position: relative; display: flex; align-items: center; min-width: 0; }
  .controls { gap: 5px; padding: 0 10px 8px; }
  .controls .circle { display: grid; place-items: center; width: var(--circle,30px); height: var(--circle,30px); padding: 0; border-radius: 50%; flex-shrink: 0; }
  .plus { background: #e8f3ff0f; margin-right: 1px; }
  .plus:hover { background: #ffffff19; }
  .send { background: var(--accent); color: var(--ink); margin-left: 3px; box-shadow: inset 0 1px 2px #ffffff38,0 1px 4px #0003; transition: background var(--fast), color var(--fast), opacity var(--fast), transform var(--fast); }
  .send:disabled { background: color-mix(in srgb, var(--accent) 41%, #1a1e2b); color: #ebf4ff; opacity: .8; }
  .send:hover:not(:disabled) { transform: translateY(-1px); }
  .stop { background: #e0e5ec; color: #24292c; }
  .controls :global(.quiet) { color: var(--faint); font-size: var(--t-small); height: 26px; padding-inline: 6px; gap: 5px; }
  .controls :global(.quiet:hover) { color: var(--text); }
  .mode-label { display: flex; align-items: center; gap: 4px; }
  .controls .plan.on, .controls .on { color: var(--accent); }
  .controls .mode-label.full { color: var(--warn); }
  .plan.on { background: var(--accent-soft); }
  .footer { border-top: 1px solid #c5d8ed24; min-height: clamp(35px, 2.85vw, 54px); padding: 2px 10px; gap: 7px; }
  .footer :global(.trigger), .thinking { padding: 0 5px; height: 26px; color: #e2e7ec; gap: 6px; font-size: var(--t-ui); }
  .footer :global(.model) { flex-shrink: 1; min-width: 58px; max-width: 46%; }
  .footer :global(.lucide-chevron-down) { color: #bdc5cc; }
  .footer > i { height: 15px; width: 1px; background: var(--line-strong); flex: none; }
  .switch { display: flex; width: 20px; height: 12px; padding: 2px; background: var(--line-strong); border-radius: 10px; }
  .switch::after { content: ''; width: 8px; height: 8px; border-radius: 50%; background: var(--text); transition: transform var(--fast); }
  .thinking[aria-pressed=true] .switch { background: var(--accent); }
  .thinking[aria-pressed=true] .switch::after { background: var(--ink); transform: translateX(8px); }
  .notice { padding: 5px 9px 0 14px; display: flex; align-items: center; color: var(--muted); font-size: var(--t-small); gap: 8px; }
  .notice .quiet { color: var(--accent); }
  .steps { background: #191d21ec; border: 1px solid var(--line); margin-bottom: 6px; border-radius: 12px; padding: 3px; }
  .steps .quiet { max-width: 100%; display: flex; font-size: var(--t-small); }
  .steps ul { max-height: 16vh; padding: 3px 8px 7px; display: grid; gap: 5px; overflow: auto; list-style: none; }
  li { display: flex; gap: 8px; align-items: baseline; color: var(--muted); overflow-wrap: anywhere; }
  li.done { color: var(--faint); } li.doing { color: var(--text); }
  .mark { width: 12px; height: 12px; border: 1px solid var(--line-strong); border-radius: 50%; flex: none; }
  .doing .mark { border: 3px solid var(--accent); }
  .done .mark { border-color: transparent; color: var(--good); }
  .att { display: flex; align-items: flex-start; flex-wrap: wrap; gap: 8px; padding: 12px 14px 2px; max-height: 18vh; overflow-y: auto; }
  .thumb { position: relative; width: 60px; height: 60px; }
  .view { width: 100%; height: 100%; border: 1px solid var(--line); border-radius: 10px; overflow: hidden; cursor: zoom-in; }
  .view img { display: block; width: 100%; height: 100%; object-fit: cover; }
  .wait { border-radius: 10px; background: var(--raised); }
  .rm, .rm2 { display: grid; place-items: center; flex: none; width: 19px; height: 19px; border-radius: 50%; }
  .rm { position: absolute; top: -5px; right: -5px; border: 1px solid var(--line-strong); background: var(--raised); }
  .rm:hover, .rm2:hover { background: #555f69; color: var(--text); }
  .file { max-width: 100%; }
  .file summary { display: flex; align-items: center; gap: 6px; max-width: 300px; height: 28px; padding: 0 4px 0 8px; border: 1px solid var(--line); border-radius: 8px; list-style: none; font-size: var(--t-small); }
  .file[open] { width: 100%; }
  .file pre { max-height: 160px; margin: 4px 0 0; padding: 8px; overflow: auto; border-radius: 7px; background: var(--bg); color: var(--muted); }
  .hits { position: absolute; z-index: 20; left: 0; right: 0; bottom: calc(100% + 6px); max-height: min(250px, 36vh); padding: 5px; overflow: auto; border-radius: 12px; }
  .hits button { display: flex; width: 100%; height: 29px; align-items: center; gap: 7px; padding: 0 8px; text-align: left; }
  .hits [aria-selected=true], .hits button:hover { background: var(--line); }
  .pending textarea { max-height: 10vh; }
  .pending .att { max-height: 9vh; }
  @media (min-width: 1650px) and (height > 700px) {
    .dock { --circle: 35px; }
    .controls { padding-inline: 13px; gap: 7px; }
    .footer { padding-inline: 14px; gap: 9px; }
    textarea { padding: 15px 19px 5px; }
  }
  @container composer (width < 560px) {
    .footer { padding-inline: 7px; gap: 4px; } .controls { padding-inline: 8px; gap: 3px; }
    .plan :global(svg) { display: none; }
    .dictating .mode-label span { display: none; }
    .footer :global(.trigger), .thinking { font-size: var(--t-small); gap: 4px; }
  }
  @container composer (width < 410px) {
    .footer { gap: 2px; } .controls :global(.quiet) { padding-inline: 3px; }
    .footer :global(.trigger), .thinking { padding-inline: 2px; }
  }
  @media (max-height: 595px) {
    .box { padding: 3px; } .box::before { inset: 3px; }
    .footer { min-height: 32px; } textarea { padding: 7px 12px 3px; min-height: 35px; max-height: 21vh; }
    .controls { padding-bottom: 6px; } .pending .notice { font-size: 11px; }
    .pending .att { max-height: 35px; } .pending textarea { max-height: 38px; }
    .pending .fields { overflow-y: auto; max-height: 17vh; }
  }
  @media (max-height: 400px) {
    .dock { margin-bottom: 6px; }
    .fields { max-height: 30vh; overflow-y: auto; }
    .pending .fields { max-height: max(57px, 18vh); }
    .att { padding: 7px 10px 0; max-height: 22vh; }
    .pending .att { padding-block: 4px 0; max-height: 29px; }
    .pending .file summary { height: 24px; }
    .pending textarea { min-height: 28px; max-height: 28px; padding-block: 2px; }
    .pending .controls { --circle: 25px; padding-bottom: 2px; }
    .controls { padding-bottom: 4px; }
    .footer { min-height: 27px; padding-block: 0; }
  }
</style>
