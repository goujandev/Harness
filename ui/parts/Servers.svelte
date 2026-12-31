<script lang="ts">
  import { app, base } from '../lib/app.svelte';
  import type { Server } from '../lib/types';
  type M = typeof app.mcp;
  type Pair = { name: string; value: string; saved: boolean };
  let edit = $state<Server | null>(null), pairs = $state<Pair[]>([]), args = $state(''), paste = $state<string | null>(null), here = $state(false), open = $state<string | null>(null), kind = $state<'command' | 'url'>('command');
  const info = (id: string) => app.mcp.info.find((i) => i.id === id);
  const WORDS = { starting: 'Starting', ready: 'Working', failed: 'Did not start', crashed: 'Stopped' };
  const status = (s: Server) => (!s.on ? 'Off' : info(s.id) ? WORDS[info(s.id)!.state] : 'Starts with the next task');
  function begin(s?: Server) {
    edit = s ? { ...s } : { id: '', name: '', folder: null, on: true, command: '', args: [], url: '', env: [], headers: [] };
    kind = edit.url ? 'url' : 'command'; args = edit.args.join('\n'); here = !!edit.folder;
    pairs = (kind === 'url' ? edit.headers : edit.env).map((name) => ({ name, value: '', saved: true }));
  }
  async function save(e: Event) {
    e.preventDefault(); if (!edit) return;
    const names = pairs.map((p) => p.name.trim()).filter(Boolean), web = kind === 'url';
    const server = { ...$state.snapshot(edit), folder: here ? (edit.folder ?? app.folder) : null, command: web ? '' : edit.command, url: web ? edit.url : '', args: web ? [] : args.split('\n').map((a) => a.trim()).filter(Boolean), env: web ? [] : names, headers: web ? names : [] };
    const m = await app.do<M>('mcp_save', { server, values: Object.fromEntries(pairs.map((p) => [p.name.trim(), p.value])) });
    if (m) { app.mcp = m; edit = null; }
  }
  async function add() { const m = await app.do<M>('mcp_paste', { text: paste, folder: here ? app.folder : null }); if (m) { app.mcp = m; paste = null; } }
  async function toggle(s: Server) { const m = await app.do<M>('mcp_save', { server: { ...s, on: !s.on }, values: {} }); if (m) app.mcp = m; }
  async function remove(s: Server) { if (!(await app.confirm(`Remove ${s.name}?`, 'Its saved keys and approvals are deleted too.', 'Remove', true))) return; const m = await app.do<M>('mcp_remove', { id: s.id }); if (m) { app.mcp = m; edit = null; } }
</script>
{#snippet scope()}{#if app.folder}<label class="row"><input type="checkbox" bind:checked={here} />Only in {base(edit?.folder ?? app.folder)}</label>{/if}{/snippet}
{#snippet care()}<p class="care">MCP servers are separate programs. They are not held to your project folder, so add only ones you trust.</p>{/snippet}
{#if paste !== null}
  <h3>Paste server JSON</h3>{@render care()}
  <textarea class="field mono" rows="12" bind:value={paste} aria-label="Server JSON" placeholder={'{ "mcpServers": { "name": { "command": "npx", "args": ["-y", "package"] } } }'}></textarea>{@render scope()}
  <div class="row end"><button class="btn" onclick={() => (paste = null)}>Cancel</button><button class="btn primary" disabled={!paste.trim()} onclick={add}>Add servers</button></div>
{:else if edit}
  <h3>{edit.id ? `Edit ${edit.name}` : 'Add server'}</h3>{#if !edit.id}{@render care()}{/if}
  <form onsubmit={save}>
    <div class="two"><div><label class="lbl" for="sn">Name</label><input id="sn" class="field" required bind:value={edit.name} /></div><div><label class="lbl" for="sk">Type</label><select id="sk" class="field" bind:value={kind}><option value="command">Program on this PC</option><option value="url">Web address</option></select></div></div>
    {#if kind === 'command'}<div><label class="lbl" for="sc">Program</label><input id="sc" class="field mono" required bind:value={edit.command} placeholder="npx" /></div><div><label class="lbl" for="sa">Arguments, one per line</label><textarea id="sa" class="field mono" rows="4" bind:value={args}></textarea></div>
    {:else}<div><label class="lbl" for="su">URL</label><input id="su" class="field mono" type="url" required bind:value={edit.url} placeholder="https://…/mcp" /></div>{/if}
    <div class="col"><span class="lbl">{kind === 'url' ? 'Headers' : 'Environment variables'}</span>
      {#each pairs as p, i}<div class="row"><input class="field mono" bind:value={p.name} aria-label="Name" placeholder={kind === 'url' ? 'Authorization' : 'API_KEY'} /><input class="field" type="password" autocomplete="off" bind:value={p.value} aria-label="Value" placeholder={p.saved ? 'Saved' : 'Value'} /><button type="button" class="btn" onclick={() => pairs.splice(i, 1)}>Remove</button></div>{/each}
      <button type="button" class="btn self" onclick={() => pairs.push({ name: '', value: '', saved: false })}>Add {kind === 'url' ? 'header' : 'variable'}</button></div>
    {@render scope()}
    <div class="row end">{#if edit.id}<button type="button" class="btn danger" onclick={() => remove(edit!)}>Remove</button>{/if}<span class="grow"></span><button type="button" class="btn" onclick={() => (edit = null)}>Cancel</button><button class="btn primary">Save and start</button></div>
  </form>
{:else}
  <h3>MCP servers</h3>{#if !app.mcp.servers.length}<p class="muted">Give the agent extra tools, such as a browser, an issue tracker or a database.</p>{/if}
  <div class="list">{#each app.mcp.servers as s (s.id)}{const i = $derived(info(s.id))}
    <div class="srv"><div class="row"><i class={['lamp', s.on && i?.state]}></i><button class="nm grow" onclick={() => (open = open === s.id ? null : s.id)} aria-expanded={open === s.id}><strong>{s.name}</strong><span class="faint">{status(s)}{#if i?.state === 'ready'}, {i.tools.length} tools{/if}{#if s.folder}, only in {base(s.folder)}{/if}</span></button>
      {#if s.on}<button class="btn" onclick={() => app.do('mcp_restart', { id: s.id })}>{i ? 'Restart' : 'Test'}</button>{/if}<button class="btn" onclick={() => toggle(s)}>{s.on ? 'Turn off' : 'Turn on'}</button><button class="btn" onclick={() => begin(s)}>Edit</button></div>
      {#if s.on && i?.error}<p class="bad">{i.error}</p>{/if}
      {#if open === s.id || (s.on && i?.error && i.log)}<div class="more">{#if i?.log}<pre class="mono">{i.log.trim()}</pre>{/if}{#if open === s.id}{#each i?.tools ?? [] as t}<p><b>{t.name}</b> <span class="faint">{t.about.split('\n')[0]}</span></p>{/each}{#if !i?.tools.length && !i?.log}<p class="faint">Nothing to show yet.</p>{/if}{/if}</div>{/if}
    </div>{/each}</div>
  <div class="row"><button class="btn primary" onclick={() => { paste = ''; here = false; }}>Paste JSON</button><button class="btn" onclick={() => begin()}>Add by hand</button></div>
{/if}
<style>
  h3 { font: 700 17px var(--display); } form, .col, .list { display: flex; flex-direction: column; gap: var(--s3); } .two { display: grid; grid-template-columns: 1fr 1fr; gap: var(--s3); } .end { justify-content: flex-end; } .self { align-self: flex-start; } input[type='checkbox'] { accent-color: var(--accent); }
  .care { padding: 10px 12px; border-radius: var(--r2); background: var(--accent-soft); } .srv { padding: 10px 10px 10px 14px; border-radius: var(--r3); background: var(--raised); } .srv .btn { background: var(--line); }
  .nm { min-width: 0; padding: 0 0 0 4px; border: 0; background: none; text-align: left; } .nm strong { display: block; font: 700 15.5px var(--display); } .nm span { font-size: var(--t-small); }
  .lamp { width: 9px; height: 9px; border-radius: 50%; background: var(--faint); flex: none; } .ready { background: var(--good); } .starting { background: var(--warn); } .failed, .crashed { background: var(--bad); }
  .more { max-height: 190px; margin-top: var(--s2); overflow: auto; } .more p { padding: 2px 0; } pre { margin: 0 0 6px; padding: var(--s2); border-radius: var(--r2); background: var(--bg); white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
