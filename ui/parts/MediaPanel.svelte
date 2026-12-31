<script lang="ts">
  import { tick, onMount } from 'svelte';
  import { Captions, Contrast, Download, FileImage, Film, FolderOpen, LoaderCircle, Maximize, Minimize, Minus, Plus, Scan, X } from '@lucide/svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { app, base, img } from '../lib/app.svelte';
  import { pictureUrl, projectPath, stamp, transcriptLines } from '../lib/media';
  import type { Media } from '../lib/types';

  let { item }: {item: Media} = $props();
  let pane: HTMLElement, stage = $state<HTMLDivElement>(), player = $state<HTMLVideoElement>();
  let dragging = $state(false), available = $state(900);
  let width = $state(0), height = $state(0), original = $state({w:0,h:0});
  let src = $state(''), failure = $state(''), light = $state(false), scale = $state(0);
  let panning = $state(false), moved = false;
  let transcript = $state(false), frame = $state(0), elapsed = $state(0);
  let converting = $state(false), compatible = $state(false), alive = true;
  const clip = $derived(item.kind === 'video' ? item.clip : null);
  const path = $derived(item.kind === 'image' ? item.path : undefined);
  const saved = $derived(item.kind === 'image' && item.id ? app.savedImages[item.id] : undefined);
  const location = $derived(path && app.folder ? projectPath(app.folder, path) : saved ?? '');
  const title = $derived(clip?.name ?? (location ? base(location) : 'Image'));
  const overlay = $derived(app.covered);
  const min = $derived(Math.min(50, Math.max(12, 27400 / available)));
  const max = $derived(Math.max(min, Math.min(87, 100 - 37800 / available)));
  const clamp = (x: number) => Math.min(max, Math.max(min, x));
  const size = $derived(clamp(app.split));
  const fit = $derived(original.w ? Math.max(.001, Math.min((width-36) / original.w, (height-36) / original.h, 1)) : 1);
  const zoom = $derived(scale || fit);
  const ready = $derived(!!src && !failure && !converting);
  const alt = $derived(clip?.frames[frame]);
  const lines = $derived(transcriptLines(clip?.transcript ?? ''));
  const currentLine = $derived(lines.findLastIndex(l => l.seconds >= 0 && l.seconds <= elapsed + .1));

  onMount(() => {
    const parent = pane.parentElement!;
    const observer = new ResizeObserver(() => available = parent.clientWidth);
    available = parent.clientWidth;
    observer.observe(parent);
    const escape = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented || app.dialog || app.overlay || app.drawer || !app.expanded || app.width <= 685) return;
      e.stopPropagation();
      e.preventDefault();
      app.expanded = false;
    };
    window.addEventListener('keydown', escape, true);
    let blob = '';
    if (item.kind === 'video') src = 'http://media.localhost/' + item.clip.id;
    else if (item.id) src = img(item.id);
    else if (item.path && app.folder) {
      void pictureUrl(app.folder, item.path).then(url => {
        if (alive) src = blob = url;
        else URL.revokeObjectURL(url);
      }).catch(e => failure = String(e));
    }
    return () => {
      alive = false;
      app.expanded = false;
      observer.disconnect();
      window.removeEventListener('keydown', escape, true);
      if (blob) URL.revokeObjectURL(blob);
      if (clip && (converting || compatible)) void app.do('cancel_video', {id:clip.id, preview:true});
    };
  });

  function resize(e: PointerEvent) {
    if (e.button !== 0 || overlay) return;
    const edge = e.currentTarget as HTMLElement;
    const start = e.clientX, initial = size;
    edge.setPointerCapture(e.pointerId);
    dragging = true;
    edge.onpointermove = move => { app.split = clamp(initial + 100 * (start - move.clientX) / available); };
    edge.onlostpointercapture = () => {
      edge.onpointermove = null;
      dragging = false;
      app.changed();
    };
  }
  function splitKeys(e: KeyboardEvent) {
    const step = e.shiftKey ? 10 : 2;
    const next = ({ArrowLeft:size+step, ArrowRight:size-step, Home:min, End:max, Enter:52} as Record<string,number>)[e.key];
    if (typeof next === 'number') { e.preventDefault(); app.split = clamp(next); app.changed(); }
  }

  async function magnify(target: number, x?: number, y?: number) {
    const node = stage;
    if (!node || !original.w) return;
    const cx = x ?? width/2, cy = y ?? height/2;
    const fraction = (s: number, at: number, space: number, dim: number) =>
      Math.max(0, Math.min(1, (s + at - Math.max(0, (space - dim*zoom)/2)) / (dim*zoom)));
    const u = fraction(node.scrollLeft, cx, width, original.w), v = fraction(node.scrollTop, cy, height, original.h);
    const cap = Math.max(1, Math.min(8, 32000 / Math.max(original.w,original.h)));
    scale = target <= fit + .001 ? 0 : Math.min(cap, target);
    await tick();
    node.scrollTo(original.w*zoom*u - cx, original.h*zoom*v - cy);
  }
  function wheel(e: WheelEvent) {
    if (!stage || !original.w || e.ctrlKey || !e.deltaY) return;
    e.preventDefault();
    const box = stage.getBoundingClientRect();
    void magnify(zoom * (e.deltaY < 0 ? 1.18 : 1/1.18), e.clientX - box.left, e.clientY - box.top);
  }
  function pan(e: PointerEvent) {
    moved = false;
    if (!scale || !stage || e.button !== 0) return;
    const elem = e.currentTarget as HTMLElement;
    elem.setPointerCapture(e.pointerId);
    const node = stage, x = e.clientX, y = e.clientY, left = node.scrollLeft, top = node.scrollTop;
    elem.onpointermove = ev => {
      if (Math.hypot(ev.clientX - x,ev.clientY - y) > 3) moved = panning = true;
      if (moved) node.scrollTo(left + x - ev.clientX, top + y - ev.clientY);
    };
    elem.onlostpointercapture = () => { elem.onpointermove = null; panning = false; };
  }
  function toggle(e: MouseEvent) {
    if (moved && e.detail) { moved = false; return; }
    const box = stage?.getBoundingClientRect();
    if (scale || !box || !e.detail) void magnify(scale ? 0 : fit < .998 ? 1 : 2);
    else void magnify(fit < .998 ? 1 : 2, e.clientX-box.left, e.clientY-box.top);
  }
  async function fallback() {
    if (!clip || !alive || converting || failure) return;
    if (compatible) { failure = 'Playback unavailable. You can still review the samples.'; return; }
    converting = true;
    const id = clip.id;
    player?.pause();
    try {
      await invoke('compatible_video',{id});
      if (!alive) { void app.do('cancel_video', {id, preview:true}); return; }
      compatible = true;
      src = 'http://media.localhost/' + id + '/preview';
    } catch (e) { failure = String(e); }
    finally { converting = false; }
  }
  function seek(seconds: number) {
    if (!clip) return;
    elapsed = Math.min(seconds,clip.duration);
    frame = Math.max(0,clip.frames.findLastIndex(f => f.seconds <= elapsed + .1));
    if (player && ready) player.currentTime = elapsed;
  }
  function time() {
    if (!clip || !player || !ready) return;
    elapsed = player.currentTime;
    frame = Math.max(0, clip.frames.findLastIndex(f => f.seconds <= elapsed + .1));
  }
</script>

<aside bind:this={pane} class:overlay class:dragging style:width={overlay ? undefined : size + '%'} aria-label={clip ? 'Video' : 'Image'}>
  {#if !overlay}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (keyboard-adjustable ARIA splitter) -->
    <div class="edge" tabindex="0" role="separator" aria-label="Resize preview" aria-orientation="vertical"
      aria-valuenow={Math.round(size)} aria-valuemin={Math.round(min)} aria-valuemax={Math.round(max)}
      title="Drag to resize · Double-click to reset" onpointerdown={resize} onkeydown={splitKeys}
      ondblclick={() => { app.split = 52; app.changed(); }}></div>
  {/if}
  <header class="row">
    {#if clip}<Film size={16}/>{:else}<FileImage size={16}/>{/if}
    <strong class="grow clip" title={location || title}>{title}</strong>
    {#if path || clip || saved}
      <button class="quiet icon" title="Show in File Explorer" aria-label="Show in File Explorer"
        onclick={() => clip ? app.do('reveal_video', {id:clip.id}) : path ? app.do('reveal_image',{folder:app.folder,path}) : item.kind === 'image' && app.do('reveal_saved_image',{id:item.id})}><FolderOpen size={16}/></button>
    {/if}
    {#if item.kind === 'image' && item.id}
      <button class="quiet icon" title="Save image as…" aria-label="Save image" onclick={() => item.kind === 'image' && app.saveImage(item.id)}><Download size={16}/></button>
    {/if}
    {#if app.width > 685}
      <button class="quiet icon" title={app.expanded ? 'Return to split view' : 'Expand preview'} aria-label={app.expanded ? 'Return to split view' : 'Expand preview'}
        onclick={() => app.expanded = !app.expanded}>{#if app.expanded}<Minimize size={15}/>{:else}<Maximize size={15}/>{/if}</button>
    {/if}
    <button class="quiet icon" aria-label="Close panel" title="Close (Esc)" onclick={() => { app.panel = null; app.focus(); }}><X size={17}/></button>
  </header>
  {#if clip}
    <div class="video">
      {#if converting || failure}
        {#if alt}<img src={img(alt.id)} alt={'Video at ' + stamp(alt.seconds)} />{/if}
      {:else if src}
        <!-- svelte-ignore a11y_media_has_caption (offline transcript below the player) -->
        <video bind:this={player} {src} controls playsinline preload="auto"
          onloadedmetadata={() => { if (!player?.videoWidth) void fallback(); else if (elapsed) player.currentTime = elapsed; }}
          ontimeupdate={time} onerror={fallback}></video>
      {/if}
    </div>
    {#if converting}<div class="message" role="status"><LoaderCircle class="spinner" size={14}/> Preparing playback on this PC…</div>
    {:else if failure}<div class="message" role="status">{failure}</div>{/if}
    <div class="videofoot row">
      {#if clip.frames.length && clip.transcript}
        <button class="quiet" aria-pressed={!transcript} onclick={() => transcript = false}><Film size={15}/>Frames</button>
        <button class="quiet" aria-pressed={transcript} onclick={() => transcript = true}><Captions size={16}/>Transcript</button>
      {:else}
        <span>{clip.frames.length ? 'Sampled frames' : 'Transcript'}</span>
      {/if}
      <span class="grow"></span>
      <span class="duration">{stamp(elapsed)} / {stamp(clip.duration)}</span>
    </div>
    {#if transcript || !clip.frames.length}
      <div class="words selectable">
        {#each lines as line,i}
          <p class:here={currentLine===i}>
            {#if line.seconds >= 0}
              <button class="time" title={'Go to ' + stamp(line.seconds)} aria-label={'Jump to ' + stamp(line.seconds)} onclick={() => seek(line.seconds)}>{stamp(line.seconds)}</button>
            {/if}
            <span>{line.text}</span>
          </p>
        {/each}
      </div>
    {:else if clip.frames.length}
      <div class="frames" aria-label="Sampled frames">
        {#each clip.frames as sample, i}
          <button title={'Go to ' + stamp(sample.seconds)} aria-label={'Go to ' + stamp(sample.seconds)} aria-pressed={i===frame} onclick={() => seek(sample.seconds)}>
            <img src={img(sample.id)} alt=""/><span>{stamp(sample.seconds)}</span>
          </button>
        {/each}
      </div>
    {/if}
  {:else}
    <div class="image" class:light bind:this={stage} bind:clientWidth={width} bind:clientHeight={height} onwheel={wheel}>
      {#if failure}
        <p class="message" role="alert">{failure}</p>
      {:else if src}
        <button class="paper" class:zoomed={!!scale} class:panning aria-label={scale ? 'Fit to panel' : 'Zoom image'}
          style:width={original.w ? original.w*zoom + 'px' : 'auto'} style:height={original.h ? original.h*zoom + 'px' : 'auto'}
          onclick={toggle} onpointerdown={pan}>
          <img {src} alt="Full size" draggable="false" style:visibility={original.w ? 'visible' : 'hidden'}
            onload={e => { const el = e.currentTarget as HTMLImageElement; original = {w:el.naturalWidth,h:el.naturalHeight}; }}
            onerror={() => failure = 'This image is unavailable.'}/>
        </button>
      {:else}<p class="message" role="status">Loading image…</p>{/if}
    </div>
    {#if ready && original.w}
      <footer>
        <span class="resolution">{original.w} × {original.h}</span>
        <div class="controls row">
          <button class="quiet icon" aria-label="Zoom out" disabled={!scale} onclick={() => magnify(zoom/1.25)}><Minus size={15}/></button>
          <button class="quiet amount" title="Actual size" aria-label="Actual size" onclick={() => magnify(1)}>{Math.round(zoom*100)}%</button>
          <button class="quiet icon" aria-label="Zoom in" disabled={zoom >= 8} onclick={() => magnify(zoom*1.25)}><Plus size={15}/></button>
          <i></i>
          <button class="quiet icon" title="Fit to panel" aria-label="Fit to panel" onclick={() => magnify(0)}><Scan size={15}/></button>
        </div>
        <button class="quiet icon tone" title="Switch backdrop" aria-label="Light backdrop" aria-pressed={light} onclick={() => light = !light}><Contrast size={15}/></button>
      </footer>
    {/if}
    {#if location}<div class="path selectable mono">{location}</div>{/if}
  {/if}
</aside>

<style>
  aside { container: preview / inline-size; position: relative; z-index: 8; display: flex; flex: none; flex-direction: column; min-width: 0; min-height: 0; color: var(--muted);
    background: linear-gradient(147deg,#1b2025f5,#13161af5); border-top: 1px solid var(--line); animation: open var(--slow) var(--ease); }
  @keyframes open { from { opacity: .3; transform: translateX(8px); } }
  .overlay { position: absolute; z-index: 16; inset: 0; background: #171b1f; }
  .edge { width: 13px; position: absolute; inset: 0 auto 0 -7px; cursor: col-resize; z-index: 2; touch-action: none; }
  .edge::before, .edge::after { content: ''; position: absolute; left: 6px; top: 0; bottom: 0; width: 1px; background: var(--line-strong); transition: background var(--fast); }
  .edge::after { height: 34px; margin-block: auto; width: 3px; left: 5px; background: #78838d; border-radius: 2px; box-shadow: 0 0 0 3px #15181b; }
  .edge:is(:hover, :focus-visible)::after, .dragging .edge::after { background: var(--accent); }
  .edge:is(:hover, :focus-visible)::before, .dragging .edge::before { background: color-mix(in srgb,var(--accent) 50%,transparent); }
  header { gap: 2px; height: 47px; flex: none; padding: 0 9px 0 15px; border-bottom: 1px solid var(--line); }
  header strong { color: var(--text); margin-inline: 5px 7px; font-size: var(--t-ui); }
  .icon { width: 29px; height: 29px; }
  .image, .video { flex: 1; min-height: 0; display: flex; overflow: auto; overscroll-behavior: contain; background: #101316; }
  .light { background: #f0f3f5; }
  .paper { cursor: zoom-in; display: block; flex-shrink: 0; margin: auto; border-radius: 1px; touch-action: none; }
  .paper.zoomed { cursor: grab; }
  .paper.panning { cursor: grabbing; }
  .paper img { width: 100%; height: 100%; display: block; pointer-events: none; }
  .path { padding: 2px 16px 13px; overflow-wrap: anywhere; max-height: 12vh; overflow-y: auto; font-size: var(--t-small); text-align: center; }
  footer { padding: 10px 12px; font-size: var(--t-small); display:grid; grid-template-columns: 1fr auto 1fr; align-items: center; gap: 6px; font-variant-numeric: tabular-nums; }
  .resolution { white-space: nowrap; color: var(--faint); }
  .controls { gap: 1px; border-radius: 10px; padding: 1px; border: 1px solid var(--line); background: #ffffff04; }
  .controls i { height: 16px; width: 1px; background: var(--line-strong); margin-inline: 3px; }
  .amount { justify-content: center; width: 49px; color: var(--text); }
  .tone { justify-self: end; }
  .video video, .video img { width: 100%; height: 100%; object-fit: contain; }
  .message { display: flex; align-items: center; justify-content: center; gap: 7px; margin: auto; max-width: 35em; padding: 15px; text-align: center; }
  .message :global(.spinner) { animation: turning 1s linear infinite; }
  @keyframes turning { to { transform: rotate(360deg); } }
  .videofoot { padding: 8px 12px; min-height: 36px; font-variant-numeric: tabular-nums; gap: 3px; }
  .videofoot button { gap: 5px; font-size: var(--t-small); }
  .videofoot button[aria-pressed=true] { background: var(--accent-soft); }
  .duration { font-size: var(--t-small); }
  [aria-pressed=true] { color: var(--accent); }
  .frames { overflow: auto; display: flex; gap: 7px; padding: 0 12px 12px; }
  .frames button { position: relative; flex: none; width: clamp(72px,19cqw,120px); overflow: hidden; aspect-ratio: 1.65; border: 2px solid transparent; }
  .frames button:is([aria-pressed=true],:focus-visible) { border-color: var(--accent); }
  .frames button:hover { filter: brightness(1.25); }
  .frames img { width: 100%; height: 100%; object-fit: cover; }
  .frames span { position: absolute; bottom: 1px; right: 2px; padding: 1px 3px; border-radius: 3px; background: #101010c9; font-size: 10px; color: white; }
  .words { max-height: 38%; overflow-y: auto; padding: 2px 16px 14px; line-height: 1.65; overflow-wrap: anywhere; }
  .words p { display:flex; align-items: flex-start; gap: 10px; }
  .words .time { font-variant-numeric: tabular-nums; flex:none; padding: 1px 5px; font-size:var(--t-small); background:var(--hover); }
  .words .time:hover, .words .here .time { color:var(--accent); background:var(--accent-soft); }
  .words .here { color:var(--text); }
  .words p+p { margin-top: 10px; }
  @container preview (width < 340px) { .duration { display:none; } .videofoot { gap: 2px; padding-inline: 8px; } }
  @container preview (width < 380px) { .resolution { visibility: hidden; width: 0; } footer { grid-template-columns: 1fr auto 1fr; } }
  @media (max-height: 480px) { header { height: 36px; } footer { padding: 5px 10px; } .path { padding-bottom: 6px; } .frames button { width: 76px; } }
</style>
