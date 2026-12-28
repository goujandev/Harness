import { Channel, invoke } from '@tauri-apps/api/core';
import type { AppEvent, Ask, Chat, FileChip, GitStatus, Live, Message, Panel, Proc, Row, Server, ServerInfo, Settings } from './types';

export interface Draft { text: string; images: string[]; files: FileChip[]; plan: boolean; editing: number | null }
const empty = (): Draft => ({ text: '', images: [], files: [], plan: false, editing: null });

class App {
  ready = $state(false);
  fatal = $state('');
  version = $state('');
  settings = $state.raw<Settings>(null!);
  keys = $state.raw<Record<string, boolean>>({});
  folders = $state.raw<string[]>([]);
  chats = $state.raw<Chat[]>([]);
  procs = $state.raw<Proc[]>([]);
  mcp = $state.raw<{ servers: Server[]; info: ServerInfo[] }>({ servers: [], info: [] });
  folder = $state<string | null>(null);
  chatId = $state<number | null>(null);
  loading = $state(false);
  rows = $state.raw<Row[]>([]);
  live = $state.raw<Live | null>(null);
  liveText = $state('');
  autoEdits = $state(false);
  git = $state.raw<GitStatus>({ repo: false, branch: '', files: [] });
  agents = $state(false);
  panel = $state.raw<Panel | null>(null);
  overlay = $state<null | 'settings' | 'palette'>(null);
  section = $state('models');
  sidebar = $state(true);
  online = $state(navigator.onLine);
  toast = $state<{ text: string; bad: boolean } | null>(null);
  dialog = $state.raw<{ title: string; body: string; action: string; danger: boolean; done: (ok: boolean) => void } | null>(null);
  draft = $state<Draft>(empty());
  /** Model picked before the chat exists. */
  pick = $state<{ model: string; effort: string } | null>(null);
  #drafts = new Map<string, Draft>();
  #held: AppEvent[] = [];
  #timer = 0;

  chat = $derived(this.chats.find((c) => c.id === this.chatId) ?? null);
  modelId = $derived(this.chat?.model ?? this.pick?.model ?? this.settings?.model);
  effort = $derived(this.chat?.effort ?? this.pick?.effort ?? this.settings?.effort);
  model = $derived(this.settings?.models.find((m) => m.id === this.modelId) ?? this.settings?.models[0]);
  running = $derived(!!this.live);
  /** Bumped when a task finishes well, so the buckle can click shut. */
  clicks = $state(0);
  hasKey = $derived(!!this.model && !!this.keys[this.model.provider === 'near' ? 'near-api-key' : `provider-${this.model.provider}`]);
  /** Servers for this folder that are not working. */
  badServers = $derived(this.mcp.servers.filter((s) => s.on && (!s.folder || s.folder === this.folder) && ['failed', 'crashed'].includes(this.mcp.info.find((i) => i.id === s.id)?.state ?? '')));
  activeProcs = $derived(this.procs.filter((p) => p.state === 'running'));

  async start() {
    const ch = new Channel<AppEvent>();
    ch.onmessage = (e) => this.#on(e);
    try {
      const b = await invoke<any>('boot', { events: ch });
      Object.assign(this, { settings: b.settings, keys: b.keys, folders: b.folders, chats: b.chats, procs: b.procs, version: b.version, mcp: b.mcp });
      this.folder = this.folders[0] ?? null;
      this.#dye();
      this.ready = true;
      this.refresh();
    } catch (e) { this.fatal = String(e); }
    addEventListener('online', () => (this.online = true));
    addEventListener('offline', () => (this.online = false));
    addEventListener('focus', () => this.refresh());
  }

  /** Call the backend; show failures instead of throwing. */
  async do<T>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
    try { return await invoke<T>(cmd, args); } catch (e) { this.say(String(e), true); }
  }
  say(text: string, bad = false) {
    this.toast = { text, bad };
    clearTimeout(this.#timer);
    this.#timer = window.setTimeout(() => (this.toast = null), bad ? 7000 : 3000);
  }
  confirm(title: string, body: string, action: string, danger = false) {
    return new Promise<boolean>((r) => (this.dialog = { title, body, action, danger, done: (ok) => { this.dialog = null; r(ok); } }));
  }

  #on(e: AppEvent) {
    if (e.type === 'procs') { void this.do<Proc[]>('procs').then((p) => p && (this.procs = p)); return; }
    if (e.type === 'mcp') { void this.do<typeof this.mcp>('mcp_list').then((m) => m && (this.mcp = m)); return; }
    if (e.type === 'chat') {
      const rest = this.chats.filter((c) => c.id !== e.chat.id);
      this.chats = [e.chat, ...rest].sort((a, b) => b.updated - a.updated);
      return;
    }
    if (!('chat' in e) || e.chat !== this.chatId) return;
    if (this.loading) { this.#held.push(e); return; }
    this.#apply(e);
  }
  #apply(e: AppEvent) {
    if (e.type === 'item') {
      const i = this.rows.findIndex((r) => r.id === e.item.id);
      this.rows = i < 0 ? [...this.rows, e.item] : this.rows.with(i, e.item);
      if (e.item.kind === 'assistant') this.liveText = '';
      if (e.item.kind === 'tool' && (e.item.diff || e.item.name === 'run_command')) this.refresh();
    } else if (e.type === 'live') {
      if (this.live && e.seq <= this.live.seq) return;
      const base = this.live ?? { subs: [], asks: [], steps: [], queued: [], since: Date.now(), text: '' };
      this.live = { ...base, seq: e.seq, phase: e.phase, line: e.line, think_ms: e.think_ms } as Live;
      this.liveText = (e.reset ? '' : this.liveText) + e.add;
    } else if (e.type === 'state') {
      this.live = e.live;
    } else if (e.type === 'done') {
      this.live = null;
      this.liveText = '';
      if (e.outcome === 'done') this.clicks++;
      this.refresh();
    }
  }

  #key() { return this.chatId ? `c${this.chatId}` : `f${this.folder}`; }
  #swap(folder: string | null, chat: number | null) {
    this.#drafts.set(this.#key(), $state.snapshot(this.draft) as Draft);
    this.folder = folder;
    this.chatId = chat;
    this.draft = this.#drafts.get(this.#key()) ?? empty();
    this.rows = []; this.live = null; this.liveText = ''; this.autoEdits = false; this.pick = null;
    if (this.panel?.kind !== 'procs') this.panel = null;
  }
  newChat(folder = this.folder) { this.#swap(folder, null); this.loading = false; this.refresh(); this.focus(); }
  async openChat(id: number) {
    const c = this.chats.find((x) => x.id === id);
    if (!c || (id === this.chatId && !this.loading)) return;
    this.#swap(c.folder, id);
    this.loading = true; this.#held = [];
    this.refresh();
    const r = await this.do<{ live: Live | null; items: Row[]; autoEdits: boolean }>('chat', { id });
    if (this.chatId !== id) return;
    this.loading = false;
    if (r) { this.rows = r.items; this.live = r.live; this.liveText = r.live?.text ?? ''; this.autoEdits = r.autoEdits; }
    for (const e of this.#held.splice(0)) this.#apply(e);
    this.focus();
  }
  focus() { requestAnimationFrame(() => document.getElementById('composer')?.focus()); }
  async addFolder(path?: string) {
    const f = path ? await this.do<string>('open_folder', { path }) : await this.do<string | null>('pick_folder');
    if (!f) return;
    this.folders = [f, ...this.folders.filter((x) => x !== f)];
    this.#dye();
    this.newChat(f);
  }
  async refresh() {
    const folder = this.folder;
    if (!folder) return;
    try {
      const [g, a] = await Promise.all([invoke<GitStatus>('git_status', { folder }), invoke<string | null>('agents_get', { folder })]);
      if (folder === this.folder) { this.git = g; this.agents = !!a; }
    } catch { /* The folder may have been removed; sending a message reports that. */ }
  }

  async send(over?: Partial<Message>) {
    const d = this.draft;
    const msg: Message = { text: d.text.trim(), images: [...d.images], files: d.files.map((f) => ({ name: f.name, text: f.text })), plan: d.plan, ...over };
    if (!this.folder || (!msg.text && !msg.images.length && !msg.files.length)) return;
    if (msg.images.length && !this.model?.images && !this.settings.vision_model) return;
    const fresh = this.chatId === null;
    try {
      if (d.editing !== null) {
        const i = d.editing;
        await invoke('resend', { chat: this.chatId, item: i, msg });
        this.rows = this.rows.filter((r) => r.id < i || r.id > i + 1e9);
        const r = await invoke<any>('chat', { id: this.chatId });
        this.rows = r.items; this.live = r.live; this.liveText = r.live?.text ?? '';
      } else {
        const id = await invoke<number>('send', { chat: this.chatId, folder: this.folder, msg, model: this.modelId, effort: this.effort });
        if (fresh) {
          const c = await invoke<any>('chat', { id });
          this.chatId = id;
          if (!this.chats.some((x) => x.id === id)) this.chats = [c.chat, ...this.chats];
          this.rows = c.items; this.live = c.live; this.liveText = c.live?.text ?? '';
        }
      }
      if (!over) this.draft = { ...empty(), plan: d.plan && this.running };
    } catch (e) { this.say(String(e), true); }
  }
  async reload() {
    if (!this.chatId) return;
    const r = await this.do<any>('chat', { id: this.chatId });
    if (r) { this.rows = r.items; this.live = r.live; this.liveText = r.live?.text ?? ''; }
  }
  stop() { if (this.chatId && this.running) void this.do('stop', { chat: this.chatId }); }
  async retry() { if (await this.do('retry', { chat: this.chatId }) !== undefined) await this.reload(); }
  answer(ask: Ask, choice: 'allow' | 'always' | 'deny', reason = '') {
    if (choice === 'always' && ask.kind === 'edit') this.autoEdits = true;
    void this.do('answer', { chat: this.chatId, ask: ask.id, decision: choice === 'deny' ? { choice, reason } : { choice } });
  }
  async setAuto(on: boolean) { this.autoEdits = on; if (this.chatId) await this.do('set_auto_edits', { chat: this.chatId, on }); }
  async setModel(model: string, effort: string) {
    const m = this.settings.models.find((x) => x.id === model);
    if (m && !m.efforts.includes(effort)) effort = m.efforts.includes('high') ? 'high' : (m.efforts[0] ?? '');
    if (this.chatId) { await this.do('set_model', { chat: this.chatId, model, effort }); this.chats = this.chats.map((c) => (c.id === this.chatId ? { ...c, model, effort } : c)); }
    else this.pick = { model, effort };
    await this.save({ model, effort });
  }
  async save(change: Partial<Settings>) {
    this.settings = { ...this.settings, ...change };
    const k = await this.do<Record<string, boolean>>('save_settings', { settings: this.settings });
    if (k) this.keys = k;
  }
  strap(folder: string | null): number { return ((folder && this.settings?.colors?.[folder]) || 0) % STRAPS.length; }
  /** Give each new folder the strap colour used least so far, and keep it. */
  #dye() {
    const colors = { ...this.settings.colors }, fresh = this.folders.filter((f) => colors[f] === undefined).reverse();
    if (!fresh.length) return;
    for (const f of fresh) {
      const uses = STRAPS.map((_, i) => this.folders.filter((x) => colors[x] === i).length);
      colors[f] = uses.indexOf(Math.min(...uses));
    }
    void this.save({ colors });
  }
  async removeChat(c: Chat) {
    if (!(await this.confirm('Delete this chat?', `“${c.title}” will be removed. Files in the folder are not touched.`, 'Delete', true))) return;
    try { await invoke('delete_chat', { chat: c.id }); } catch (e) { return this.say(String(e), true); }
    this.chats = this.chats.filter((x) => x.id !== c.id);
    if (this.chatId === c.id) this.newChat();
  }
  async branch(item: number) {
    const id = await this.do<number>('branch', { chat: this.chatId, item });
    if (!id) return;
    const r = await this.do<any>('chat', { id });
    if (r) { this.chats = [r.chat, ...this.chats]; await this.openChat(id); this.say('Branched into a new chat'); }
  }
  async edit(row: Row & { kind: 'user' }) {
    const full = await this.do<any>('item', { id: row.id });
    if (full) { this.draft = { text: full.text, images: full.images, files: full.files, plan: full.plan, editing: row.id }; this.focus(); }
  }
  async undo(task: number) {
    try {
      const changed = await invoke<string[]>('undo', { chat: this.chatId, task, force: false });
      if (changed.length) {
        if (!(await this.confirm('Overwrite newer changes?', `Changed since this task: ${changed.join(', ')}. Undoing puts back the version from before the task.`, 'Undo anyway', true))) return;
        await invoke('undo', { chat: this.chatId, task, force: true });
      }
      this.say('File changes undone');
      this.refresh();
    } catch (e) { this.say(String(e), true); }
  }
  openFile(path: string) { void this.do('open_file', { folder: this.folder, path: path.replace(/:\d+(:\d+)?$/, '') }); }
  add(list: any[] | undefined) {
    for (const x of list ?? []) {
      if (x.error) this.say(x.error, true);
      else if (x.image) this.draft.images.push(x.image.id);
      else if (x.file) this.draft.files.push(x.file);
      else if (x.folder) void this.addFolder(x.folder);
    }
  }
}
export const STRAPS = [['Copper', '#e89b6c'], ['Marigold', '#ecbb4b'], ['Moss', '#a3c56f'], ['Sky', '#7fbde0'], ['Coral', '#f08674'], ['Orchid', '#cfa0e0']] as const;
export const app = new App();
export const base = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;
export const img = (id: string) => `http://img.localhost/${id}`;
export const money = (n: number) => (n === 0 ? '0¢' : n < 0.0001 ? '<0.01¢' : n < 1 ? `${(n * 100).toFixed(n < 0.1 ? 2 : 1)}¢` : `$${n.toFixed(2)}`);
export const secs = (ms: number) => { const s = Math.max(1, Math.round(ms / 1000)); return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${s % 60}s`; };
export const effortName = (e: string) => ({ none: 'Off', low: 'Low', medium: 'Medium', high: 'High', xhigh: 'Extra high', max: 'Max', minimal: 'Minimal' })[e] ?? e;
