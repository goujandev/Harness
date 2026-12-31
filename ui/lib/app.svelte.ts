import { Channel, invoke } from '@tauri-apps/api/core';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { effortFor, enabled, keyFor, look, remote } from './models';
import type { Appearance, AppEvent, ApprovalMode, Ask, Chat, FileChip, GitStatus, Limit, Live, Message, Panel, Proc, Row, Server, ServerInfo, Settings, Usage, Video } from './types';
import { picturePath } from './media';

export interface Draft extends Message { editing: number | null }
export interface ScrollPosition { top: number; pinned: boolean; anchor?: string; offset?: number }
interface Route { folder: string | null; chat: number | null }
interface Preference { model?: string; effort?: string; chat?: number | null }
type Notice = 'error' | 'unread' | 'paused';
export type Status = Notice | 'waiting' | 'running' | '';
export const statusLabel = { error: 'Error', waiting: 'Needs approval', paused: 'Paused', unread: 'New reply', running: 'Working', '': '' };
export const emptyDraft = (): Draft => ({ text: '', images: [], files: [], plan: false, editing: null });
const hasContent = (d: Draft) => !!(d.text || d.files.length || d.images.length || d.videos?.length);
const draftKey = (folder: string | null, chat: number | null) => chat ? 'chat:' + chat : 'folder:' + (folder ?? '');
interface Snapshot { live: Live | null; chat: Chat; items: Row[]; mode: ApprovalMode; usage: Usage }
interface Desktop {
  zoom?: number; split?: number;
  folder: string | null; projects: Record<string, Preference>; drafts: Record<string, Draft>; pending: Record<string, Draft[]>;
  pins: number[]; archive: number[]; notices: Record<number, Notice>; positions: Record<number, ScrollPosition>; sidebar: boolean;
}

class App {
  ready = $state(false);
  fatal = $state('');
  version = $state('');
  updatePhase = $state<'idle' | 'checking' | 'downloading' | 'ready' | 'installing'>('idle');
  updateVersion = $state('');
  updateProgress = $state(-1);
  updateLabel = $derived(this.updatePhase === 'checking' ? 'Checking for updates…'
    : this.updatePhase === 'downloading' ? 'Downloading update' + (this.updateProgress >= 0 ? ' · ' + this.updateProgress + '%' : '…')
    : this.updatePhase === 'ready' ? 'Update & Restart · Alloy ' + this.updateVersion
    : this.updatePhase === 'installing' ? 'Installing update…' : 'Check for Updates');
  glass = $state(false);
  settings = $state.raw<Settings>(null!);
  keys = $state.raw<Record<string, boolean>>({});
  folders = $state.raw<string[]>([]);
  chats = $state.raw<Chat[]>([]);
  procs = $state.raw<Proc[]>([]);
  mcp = $state.raw<{ servers: Server[]; info: ServerInfo[] }>({ servers: [], info: [] });
  folder = $state<string | null>(null);
  chatId = $state<number | null>(null);
  loading = $state(false);
  loadError = $state('');
  chatUnavailable = $derived(this.loading || !!this.loadError);
  sending = $state(false);
  rows = $state.raw<Row[]>([]);
  live = $state.raw<Live | null>(null);
  liveText = $state('');
  defaultMode = $derived<ApprovalMode>(this.settings?.ask_by_default ? 'ask' : this.settings?.review_by_default ? 'ai_review' : 'smart');
  mode = $state<ApprovalMode>('smart');
  changingMode = $state(false);
  git = $state.raw<GitStatus>({ repo: false, branch: '', files: [] });
  agents = $state(false);
  panel = $state.raw<Panel | null>(null);
  savedImages = $state<Record<string,string>>({});
  videoStatus = $state<Record<string, { progress: string; error?: string }>>({});
  overlay = $state<null | 'settings' | 'palette'>(null);
  section = $state('appearance');
  sidebar = $state(true);
  zoom = $state(100);
  split = $state(52);
  width = $state(window.innerWidth);
  viewing = $derived(this.panel?.kind === 'image' || this.panel?.kind === 'video');
  expanded = $state(false);
  covered = $derived(this.viewing && (this.expanded || this.width <= 685));
  compactNav = $derived(this.width <= 685 || (this.viewing && this.width < 1020));
  drawer = $state(false);
  showSidebar = $derived(this.compactNav ? this.drawer : this.sidebar);
  view = $state<'chats' | 'projects' | 'archive'>('chats');
  online = $state(navigator.onLine);
  toast = $state<{ text: string; bad: boolean } | null>(null);
  dialog = $state.raw<{ title: string; body: string; action: string; danger: boolean; done: (ok: boolean) => void } | null>(null);
  draft = $state<Draft>(emptyDraft());
  projects = $state<Record<string, Preference>>({});
  pins = $state<number[]>([]);
  archive = $state<number[]>([]);
  notices = $state<Record<number, Notice>>({});
  usage = $state.raw<Usage | null>(null);
  limits = $state<Record<string, Limit[]>>({});
  limitTimes = $state<Record<string, number>>({});
  history = $state.raw<Route[]>([]);
  index = $state(-1);
  #drafts = new Map<string, Draft>();
  #pending: Record<string, Draft[]> = {};
  #positions: Record<number, ScrollPosition> = {};
  #held: AppEvent[] = [];
  #timer = 0;
  #persist = 0;
  #load = 0;
  #saveQueue = Promise.resolve();
  #disk = Promise.resolve();
  #readUsage = 0;
  #lastLimits = new Map<string, number>();
  #frozen = false;

  chat = $derived(this.chats.find(c => c.id === this.chatId) ?? null);
  appearance = $derived(look(this.settings?.appearance));
  tint = $derived(this.appearance.artwork === 'maria' ? this.appearance.maria : this.appearance.owl);
  accent = $derived(this.appearance.independent || this.appearance.artwork === 'none' ? this.appearance.accent : this.tint);
  #preference = $derived(this.projects[this.folder ?? '']);
  models = $derived(this.settings?.models.filter(enabled) ?? []);
  // An unavailable project selection needs an explicit replacement. Falling through
  // to a different connection here could silently turn a subscription into an API bill.
  modelId = $derived(this.chat?.model ?? this.#preference?.model ?? this.settings?.model ?? '');
  model = $derived(this.settings?.models.find(m => m.id === this.modelId && (this.chat || enabled(m))));
  provider = $derived(this.settings?.providers.find(p => p.id === this.model?.provider));
  effort = $derived(effortFor(this.model, this.chat?.effort ?? (this.#preference?.model === this.modelId ? this.#preference?.effort : this.settings?.effort)));
  running = $derived(!!this.live || !!this.chat?.running);
  hasKey = $derived(!!this.provider && (this.provider.kind !== 'api' || !!this.keys[keyFor(this.provider.id)]));
  available = $derived(!!this.model && (!!this.chat || enabled(this.model)) && this.hasKey);
  vision = $derived(this.provider?.kind === 'api' && this.models.find(m => m.id === this.settings.vision_model && m.images && this.settings.providers.some(p => p.id === m.provider && p.kind === 'api')));
  badServers = $derived(this.mcp.servers.filter(s => s.on && (!s.folder || s.folder === this.folder) && ['failed', 'crashed'].includes(this.mcp.info.find(i => i.id === s.id)?.state ?? '')));
  activeProcs = $derived(this.procs.filter(p => p.state === 'running'));
  canBack = $derived(this.index > 0);
  canForward = $derived(this.index + 1 < this.history.length);

  async start() {
    const ch = new Channel<AppEvent>();
    ch.onmessage = e => this.#on(e);
    try {
      const b = await invoke<{ version: string; settings: Settings; keys: Record<string, boolean>; folders: string[]; chats: Chat[];
        procs: Proc[]; mcp: { servers: Server[]; info: ServerInfo[] }; glass: boolean; desktop?: Desktop }>('boot', { events: ch });
      const { desktop: p, ...loaded } = b;
      Object.assign(this, loaded);
      this.folders = [...new Set([...b.folders, ...b.chats.map(c => c.folder)])];
      this.projects = p?.projects ?? {};
      // Older versions saved the model on the chat only. Seed each project's
      // preference from its latest chat before consulting the global fallback.
      if (!p?.projects) {
        for (const c of [...b.chats].sort((a, b) => b.updated - a.updated || b.id - a.id)) {
          this.projects[c.folder] ??= { model: c.model, effort: c.effort };
        }
      }
      this.pins = p?.pins ?? [];
      this.archive = p?.archive ?? [];
      this.notices = p?.notices ?? {};
      this.sidebar = p?.sidebar !== false;
      if (typeof p?.split === 'number') this.split = Math.min(87, Math.max(12, p.split));
      if (typeof p?.zoom === 'number') await this.setZoom(p.zoom, true);
      this.#drafts = new Map(Object.entries(p?.drafts ?? {}));
      this.#pending = p?.pending ?? {};
      this.#positions = p?.positions ?? {};
      const folder = p?.folder && this.folders.includes(p.folder) ? p.folder : this.folders[0] ?? null;
      await this.selectProject(folder);
      this.ready = true;
      void this.checkUpdate(true);
    } catch (e) { this.fatal = String(e); }
    addEventListener('online', () => (this.online = true));
    addEventListener('offline', () => (this.online = false));
    addEventListener('focus', () => { this.seen(); void this.refresh(); });
    document.addEventListener('visibilitychange', () => document.hidden ? void this.flush() : this.seen());
  }

  async do<T>(cmd: string, args?: Record<string, unknown> | Uint8Array): Promise<T | undefined> {
    try { return await invoke<T>(cmd, args); } catch (e) { this.say(String(e), true); }
  }
  say(text: string, bad = false) {
    this.toast = { text, bad };
    clearTimeout(this.#timer);
    this.#timer = window.setTimeout(() => (this.toast = null), bad ? 7000 : 3000);
  }
  confirm(title: string, body: string, action: string, danger = false) {
    return new Promise<boolean>(r => (this.dialog = { title, body, action, danger, done: ok => { this.dialog = null; r(ok); } }));
  }
  settingsPage(section = 'appearance') { this.section = section; this.overlay = 'settings'; }
  focus() { requestAnimationFrame(() => { if (!this.overlay && !this.dialog && !this.drawer && !this.covered) document.getElementById('composer')?.focus({ preventScroll: true }); }); }
  closeOverlay() { this.overlay = null; this.focus(); }
  toggleSidebar() {
    if (this.compactNav) this.drawer = !this.drawer;
    else this.sidebar = !this.sidebar;
  }
  async setZoom(percent: number, restore = false) {
    const previous = this.zoom;
    const scale = Math.max(70, Math.min(160, Math.round(percent / 10) * 10));
    if (previous === scale && !restore) return;
    this.zoom = scale;
    try {
      await getCurrentWebview().setZoom(scale / 100);
      if (!restore && scale === this.zoom) { this.say('Zoom ' + scale + '%'); this.changed(); }
    } catch {
      if (scale === this.zoom) { this.zoom = previous; this.say('Could not change window zoom.', true); }
    }
  }
  async checkUpdate(automatic = false) {
    if (this.updatePhase !== 'idle') {
      if (!automatic) this.say(this.updateLabel);
      return;
    }
    this.updatePhase = 'checking';
    this.updateProgress = -1;
    const progress = new Channel<number>();
    progress.onmessage = percent => {
      if (this.updatePhase !== 'checking' && this.updatePhase !== 'downloading') return;
      this.updatePhase = 'downloading';
      this.updateProgress = percent;
    };
    try {
      const version = await invoke<string | null>('prepare_update', { progress });
      if (!version) {
        this.updatePhase = 'idle';
        if (!automatic) this.say('Alloy ' + this.version + ' is up to date.');
        return;
      }
      this.updateVersion = version;
      this.updatePhase = 'ready';
      this.say('Alloy ' + version + ' is ready. Select Update & Restart above Settings.');
    } catch (error) {
      this.updatePhase = 'idle';
      if (!automatic) this.say(String(error), true);
    }
  }
  async updateAction() {
    if (this.updatePhase !== 'ready') return this.checkUpdate();
    if (this.dialog || this.#frozen) return;
    const busy = () => this.sending || this.chats.some(c => c.running || c.waiting) || this.activeProcs.length > 0;
    if (busy()) { this.say('Finish active tasks and background processes before restarting Alloy.'); return; }
    const confirmed = await this.confirm('Update Alloy to ' + this.updateVersion + '?',
      'Alloy will save your drafts, install the verified update and restart. Your chats, settings and connections will stay in place.', 'Update & Restart');
    if (!confirmed) return;
    if (busy()) { this.say('Wait for active work to finish before restarting Alloy.'); return; }
    this.updatePhase = 'installing';
    try {
      await this.flush(true);
      await invoke('install_update', { version: this.updateVersion });
    } catch (error) {
      this.updatePhase = 'ready';
      this.say(String(error), true);
    }
  }
  async closeWindow() { await this.flush(); await this.do('close_window'); }
  async quit() { await this.flush(); await this.do('quit_app'); }

  // This allowlist is intentionally separate from Settings. Chat permissions, active
  // grants, CLI responses and keys are never included in the persisted desktop.
  changed() {
    if (!this.ready || this.#frozen) return;
    clearTimeout(this.#persist);
    this.#persist = window.setTimeout(() => void this.flush(), 350);
  }
  async flush(required = false) {
    clearTimeout(this.#persist);
    if (!this.ready || this.#frozen) {
      if (required) throw new Error('Wait for the workspace to finish loading before updating.');
      return;
    }
    this.#drafts.set(draftKey(this.folder, this.chatId), this.draft);
    const desktop: Desktop = {
      zoom: this.zoom, split: this.split,
      folder: this.folder, projects: this.projects, pins: this.pins, archive: this.archive, notices: this.notices,
      positions: this.#positions, sidebar: this.sidebar, pending: this.#pending,
      drafts: Object.fromEntries([...this.#drafts].filter(([, d]) => hasContent(d) || d.plan)),
    };
    const snapshot = $state.snapshot(desktop);
    const write = this.#disk.then(() => invoke<void>('save_desktop', { desktop: snapshot }));
    this.#disk = write.catch(error => { if (!required) this.say(String(error), true); });
    await Promise.all([required ? write : this.#disk, this.#saveQueue]);
  }
  async importBackup() {
    if (!await this.confirm('Replace everything with a backup?', 'This replaces all current chats, drafts and settings. API keys stay as they are.', 'Choose backup', true)) return;
    await this.flush();
    this.#frozen = true;
    if (await this.do<boolean>('import_backup')) location.reload();
    else this.#frozen = false;
  }
  async exportBackup() {
    await this.flush();
    const f = await this.do<string | null>('export_backup');
    if (f) this.say('Saved ' + base(f));
  }
  scrollForChat(): ScrollPosition | undefined { return this.chatId ? this.#positions[this.chatId] : undefined; }
  saveScroll(pos: ScrollPosition) {
    if (this.chatId && !this.chatUnavailable) { this.#positions[this.chatId] = pos; this.changed(); }
  }
  async save(change: Partial<Settings>) {
    const before = this.settings;
    const updated = { ...before, ...change };
    // Disabling or removing a reviewer revokes the selection. Re-enabling a
    // model later must never silently restore permission to review actions.
    if (change.models && updated.reviewer_model && (
      !updated.models.some(m => m.id === updated.reviewer_model && enabled(m)) ||
      (updated.reviewer_model === before.reviewer_model && !before.models.some(m => m.id === before.reviewer_model && enabled(m)))
    )) {
      updated.reviewer_model = null;
      updated.reviewer_effort = 'low';
    }
    this.settings = updated;
    let ok = false;
    this.#saveQueue = this.#saveQueue.then(async () => {
      const k = await this.do<Record<string, boolean>>('save_settings', { settings: updated });
      if (k) { this.keys = k; ok = true; }
      else if (this.settings === updated) this.settings = before;
    });
    await this.#saveQueue;
    return ok;
  }
  customize(change: Partial<Appearance>) { return this.save({ appearance: { ...this.appearance, ...change } }); }
  seen() {
    if (this.chatId && !this.chatUnavailable && this.notices[this.chatId] && !document.hidden && document.hasFocus()) {
      delete this.notices[this.chatId];
      this.changed();
    }
  }
  status(c: Chat): Status { return c.waiting ? 'waiting' : c.running ? 'running' : this.notices[c.id] ?? ''; }
  groupStatus(chats: Chat[]): Status {
    const present = new Set(chats.map(c => this.status(c)));
    return (['waiting', 'error', 'paused', 'unread', 'running'] as const).find(s => present.has(s)) ?? '';
  }
  #on(e: AppEvent) {
    if (e.type === 'procs') { void this.do<Proc[]>('procs').then(p => p && (this.procs = p)); return; }
    if (e.type === 'mcp') { void this.do<typeof this.mcp>('mcp_list').then(m => m && (this.mcp = m)); return; }
    if (e.type === 'chat') {
      this.chats = [e.chat, ...this.chats.filter(c => c.id !== e.chat.id)].sort((a, b) => b.updated - a.updated);
      if (e.chat.running && this.notices[e.chat.id]) { delete this.notices[e.chat.id]; this.changed(); }
      return;
    }
    if (e.type === 'done' && e.outcome !== 'stopped' && (e.chat !== this.chatId || document.hidden || !document.hasFocus())) {
      this.notices[e.chat] = e.outcome === 'error' ? 'error' : e.outcome === 'done' ? 'unread' : 'paused';
      this.changed();
    }
    if (e.chat !== this.chatId) return;
    if (this.loading) { this.#held.push(e); return; }
    if (this.loadError) return;
    this.#apply(e);
  }
  #apply(e: AppEvent) {
    if (e.type === 'item') {
      const i = this.rows.findIndex(r => r.id === e.item.id);
      this.rows = i < 0 ? [...this.rows, e.item] : this.rows.with(i, e.item);
      if (e.item.kind === 'assistant') { this.liveText = ''; void this.readUsage(); }
      if (e.item.kind === 'review' && e.item.model) void this.readUsage();
      if (e.item.kind === 'tool' && (e.item.diff || e.item.name === 'run_command')) void this.refresh();
    } else if (e.type === 'live') {
      if (this.live && e.seq <= this.live.seq) return;
      const base = this.live ?? { subs: [], asks: [], steps: [], queued: [], since: Date.now(), text: '' };
      this.live = { ...base, seq: e.seq, phase: e.phase, line: e.line, think_ms: e.think_ms };
      this.liveText = (e.reset ? '' : this.liveText) + e.add;
    } else if (e.type === 'state') {
      if (!this.live || this.live.seq <= e.live.seq) this.live = e.live;
    } else if (e.type === 'done') {
      this.live = null;
      this.liveText = '';
      void this.readUsage();
      void this.refresh();
    }
  }
  async readUsage() {
    const chat = this.chatId, n = ++this.#readUsage;
    if (!chat) return;
    const u = await this.do<Usage>('usage', { chat });
    if (u && chat === this.chatId && n === this.#readUsage) this.recordUsage(u);
  }
  recordUsage(u: Usage | null) {
    this.usage = u;
    if (u?.limits && this.provider && this.provider.kind !== 'api') this.recordLimits(this.provider.id, u.limits);
  }
  recordLimits(provider: string, value: Limit[]) {
    this.limits[provider] = value;
    const time = Date.now();
    const measured = Math.min(time, ...value.map(l => l.measured_at ?? time));
    this.limitTimes[provider] = measured;
    if (value.length) this.#lastLimits.set(provider, measured);
  }
  async refreshLimits() {
    const p = this.provider;
    if (!p || p.kind === 'api' || Date.now() - (this.#lastLimits.get(p.id) ?? 0) < 60_000) return;
    this.#lastLimits.set(p.id, Date.now());
    try { this.recordLimits(p.id, await invoke<Limit[]>('refresh_limits', { provider: p.id })); }
    catch { /* Optional quota data. Connection errors appear in Settings and on send. */ }
  }

  #remember(patch: Preference) {
    const key = this.folder ?? '';
    this.projects[key] = { ...this.projects[key], ...patch };
    this.changed();
  }
  async #navigate(folder: string | null, id: number | null, record = true) {
    this.drawer = false;
    const same = folder === this.folder && id === this.chatId;
    this.view = !folder ? 'projects' : id && this.archive.includes(id) ? 'archive' : 'chats';
    if (same && this.index !== -1) { if (this.loadError) await this.reload(); this.seen(); this.focus(); return; }
    if (record) {
      this.history = [...this.history.slice(0, this.index + 1), { folder, chat: id }].slice(-150);
      this.index = this.history.length - 1;
    }
    if (this.ready) this.#drafts.set(draftKey(this.folder, this.chatId), this.draft);
    this.folder = folder;
    this.chatId = id;
    this.draft = this.#drafts.get(draftKey(folder, id)) ?? emptyDraft();
    this.#remember({ chat: id });
    this.rows = []; this.live = null; this.liveText = ''; this.mode = this.defaultMode; this.usage = null;
    this.git = { repo: false, branch: '', files: [] };
    this.agents = false;
    this.#readUsage++;
    if (this.panel?.kind !== 'procs') this.panel = null;
    this.loading = false;
    this.loadError = '';
    this.#load++;
    this.#held = [];
    if (id) await this.reload();
    else void this.refresh();
    if (this.chatId === id && this.folder === folder) { this.seen(); this.focus(); }
  }
  async navigateBy(step: -1 | 1) {
    if (this.dialog || this.overlay) return;
    const route = this.history[this.index + step];
    if (!route) return;
    this.index += step;
    await this.#navigate(route.folder, route.chat, false);
  }
  async selectProject(folder: string | null) {
    const remembered = folder ? this.projects[folder]?.chat : null;
    const last = remembered === null ? null : this.chats.find(c => c.folder === folder && c.id === remembered)
      ?? this.chats.find(c => c.folder === folder && !this.archive.includes(c.id));
    await this.#navigate(folder, last?.id ?? null);
  }
  newChat(folder = this.folder) { return this.#navigate(folder, null); }
  async openChat(id: number) {
    const c = this.chats.find(x => x.id === id);
    if (c) await this.#navigate(c.folder, id);
  }
  async reload() {
    const id = this.chatId;
    if (!id) return;
    const ticket = ++this.#load;
    this.loading = true;
    this.loadError = '';
    this.#held = [];
    let r: Snapshot;
    try {
      r = await invoke<Snapshot>('chat', { id });
      if (!r || r.chat?.id !== id || r.chat.folder !== this.folder || !['ask','smart','ai_review','edits','full'].includes(r.mode)) throw Error('The saved chat or its permissions could not be read.');
    } catch (e) {
      if (ticket !== this.#load) return;
      this.#held = [];
      this.loadError = String(e) || 'Please try again.';
      this.loading = false;
      return;
    }
    if (ticket !== this.#load) return;
    this.loading = false;
    this.rows = r.items;
    if (this.chat?.model !== r.chat.model || this.chat?.effort !== r.chat.effort) {
      this.chats = this.chats.map(c => c.id === id ? { ...c, model: r.chat.model, effort: r.chat.effort } : c);
    }
    this.live = r.live;
    this.liveText = r.live?.text ?? '';
    this.mode = r.mode;
    this.recordUsage(r.usage ?? null);
    this.seen();
    for (const e of this.#held.splice(0)) this.#apply(e);
    void this.refresh();
  }
  async addFolder(path?: string) {
    const f = path ? await this.do<string>('open_folder', { path }) : await this.do<string | null>('pick_folder');
    if (!f) return;
    const selection = !this.folder && this.#preference?.model ? { model: this.modelId, effort: this.effort } : null;
    const unassigned = !this.folder && (hasContent(this.draft) || this.draft.plan) ? this.draft : null;
    this.folders = [f, ...this.folders.filter(x => x !== f)];
    if (unassigned) this.draft = emptyDraft();
    await this.selectProject(f);
    if (unassigned || selection) {
      await this.newChat(f);
      if (selection) this.#remember(selection);
      if (unassigned) this.#carry(unassigned);
    }
    this.changed();
    return f;
  }
  async refresh() {
    const folder = this.folder;
    if (!folder) return;
    try {
      if (this.panel?.kind === 'changes') {
        const g = await invoke<GitStatus>('git_status', { folder, smart: this.mode === 'smart' || this.mode === 'ai_review' || this.draft.plan });
        if (folder === this.folder) this.git = g;
      }
      const a = await invoke<string | null>('agents_get', { folder });
      if (folder === this.folder) this.agents = !!a;
    } catch { /* Missing folders are reported when a message is sent. */ }
  }
  showChanges() { this.panel = this.panel?.kind === 'changes' ? null : { kind: 'changes' }; void this.refresh(); }

  async send(over?: Partial<Message>) {
    if (this.changingMode || this.sending || this.chatUnavailable || this.#frozen) return;
    if (!this.folder) { await this.addFolder(); return; }
    if (!this.available) { this.settingsPage('models'); return; }
    const d = this.draft;
    const msg: Message = { text: d.text.trim(), images: [...d.images], files: d.files.map(f => ({ name: f.name, text: f.text })), plan: d.plan, ...over };
    if (!over && d.videos?.length) msg.videos = $state.snapshot(d.videos);
    if (!msg.text && !msg.images.length && !msg.files.length && !msg.videos?.length) return;
    if (msg.videos?.some(v => !v.duration)) { this.say('Finish preparing the video before sending.'); return; }
    if (!this.model?.images && msg.videos?.some(v => !v.transcript)) {
      this.say('This recording has no transcript. Choose a model that can see its frames.', true); return;
    }
    if (msg.images.length && !this.model?.images && !this.vision) {
      this.say('Choose a model that supports images or remove the attachment.', true);
      return;
    }
    const chat = this.chatId, folder = this.folder, model = this.modelId, effort = this.effort, mode = this.mode;
    const key = draftKey(folder, chat);
    this.sending = true;
    try {
      if (d.editing !== null && !over) {
        await invoke('resend', { chat, item: d.editing, msg });
        if (this.chatId === chat) { this.draft = { ...emptyDraft(), plan: msg.plan }; await this.reload(); }
        else this.#drafts.delete(key);
      } else {
        const id = await invoke<number>('send', { chat, folder, msg, model, effort, mode });
        const here = this.chatId === chat && this.folder === folder;
        if (!over) {
          const next = this.#pending[key]?.shift() ?? { ...emptyDraft(), plan: chat !== null && msg.plan };
          this.#drafts.set(key, next);
          if (here) this.draft = next;
        } else if (over.plan !== undefined) d.plan = over.plan;
        this.projects[folder] = { ...this.projects[folder], model, effort };
        if (chat === null) {
          if (msg.plan) this.#drafts.set(draftKey(folder, id), { ...emptyDraft(), plan: true });
          // A fast provider can emit its first turn before send returns.
          if (!this.chats.some(c => c.id === id)) {
            const r = await invoke<Snapshot>('chat', { id });
            if (!this.chats.some(c => c.id === id)) this.chats = [r.chat, ...this.chats];
          }
          if (this.folder === folder && this.chatId === null) await this.#navigate(folder, id);
          else if (this.projects[folder]?.chat === null) this.projects[folder].chat = id;
        }
        this.changed();
      }
    } catch (e) {
      this.say(String(e), true);
      if (chat && this.chatId === chat) await this.reload();
    } finally { this.sending = false; }
  }
  stop() { if (this.chatId && this.running) void this.do('stop', { chat: this.chatId }); }
  async retry() {
    if (this.chatUnavailable) return;
    const chat = this.chatId;
    if (await this.do('retry', { chat }) !== undefined && chat === this.chatId) await this.reload();
  }
  answer(ask: Ask, choice: 'allow' | 'always' | 'session_read' | 'deny', reason = '') {
    if (this.chatUnavailable) return;
    if (choice === 'always' && ask.kind === 'edit' && this.mode === 'ask') this.mode = 'edits';
    void this.do('answer', { chat: this.chatId, ask: ask.id, decision: choice === 'deny' ? { choice, reason } : { choice } });
  }
  async setDefaultMode(mode: string) {
    const previous = this.defaultMode;
    if (await this.save({ ask_by_default: mode === 'ask', review_by_default: mode === 'ai_review' }) && this.chatId === null && this.mode === previous) this.mode = this.defaultMode;
  }
  async setMode(mode: ApprovalMode) {
    if (this.chatUnavailable || this.changingMode || this.sending || this.mode === mode) return;
    const chat = this.chatId, folder = this.folder, model = this.modelId;
    this.changingMode = true;
    try {
      if (mode === 'full') {
        const ok = await this.confirm('Enable Full Access for this chat?',
          'The agent can run commands, install software, delete files anywhere your Windows account can and use connected tools without asking. Plan stays read-only. Full Access ends when you change modes or quit the app.',
          'Enable Full Access', true);
        if (!ok || chat !== this.chatId || folder !== this.folder || model !== this.modelId || this.chatUnavailable) return;
      }
      const next = chat ? await this.do<ApprovalMode>('set_mode', { chat, mode }) : mode;
      if (next && this.chatId === chat && this.folder === folder && this.modelId === model) {
        this.mode = next;
        if (next === 'smart') this.say('Smart Auto · Deletions and installs need approval');
        if (next === 'ai_review') {
          const reviewer = this.models.find(m => m.id === this.settings.reviewer_model);
          this.say(reviewer && this.model && remote(reviewer).toLowerCase() !== remote(this.model).toLowerCase()
            ? 'AI Review · ' + reviewer.label : 'Choose a different reviewer in Settings → Permissions');
        }
        void this.refresh();
      }
    } finally { this.changingMode = false; }
  }
  #carry(draft: Draft) {
    const key = draftKey(this.folder, null);
    if (hasContent(this.draft) || this.draft.plan) (this.#pending[key] ??= []).unshift(this.draft);
    this.draft = { ...draft, editing: null };
  }
  async setModel(model: string, requested?: string) {
    if (this.chatUnavailable || this.sending) return;
    const m = this.settings.models.find(x => x.id === model && (enabled(x) || this.chat?.model === model));
    if (!m) return;
    const effort = effortFor(m, requested ?? this.effort);
    const chat = this.chatId;
    if (chat && model !== this.modelId) {
      const old = this.draft;
      const carry = hasContent(old) || old.plan;
      if (carry) this.draft = emptyDraft();
      // No messages, session modes or grants cross a model boundary.
      void this.newChat();
      if (carry) this.#carry(old);
      this.say('Started a new chat with ' + m.label);
    } else if (chat) {
      if (await this.do('set_model', { chat, model, effort }) === undefined) return;
      this.chats = this.chats.map(c => c.id === chat ? { ...c, effort } : c);
      if (this.chatId !== chat) return;
    }
    if (!chat && model !== this.modelId && this.mode === 'full') this.mode = this.defaultMode;
    this.#remember({ model, effort });
    this.focus();
  }
  togglePin(id: number) { this.pins = this.pins.includes(id) ? this.pins.filter(x => x !== id) : [id, ...this.pins]; this.changed(); }
  toggleArchive(c: Chat) {
    if (this.archive.includes(c.id)) {
      this.archive = this.archive.filter(x => x !== c.id);
      if (this.chatId === c.id) this.view = 'chats';
    } else {
      this.archive = [...this.archive, c.id];
      this.pins = this.pins.filter(x => x !== c.id);
      if (this.chatId === c.id) void this.newChat();
    }
    this.changed();
  }
  strap(folder: string | null): number { return (this.settings?.colors?.[folder ?? ''] ?? STRAPS.length - 1) % STRAPS.length; }
  #prune(ids: number[], folder?: string) {
    const gone = new Set(ids);
    this.chats = this.chats.filter(c => !gone.has(c.id));
    this.pins = this.pins.filter(x => !gone.has(x));
    this.archive = this.archive.filter(x => !gone.has(x));
    for (const id of ids) {
      delete this.#positions[id]; delete this.notices[id]; this.#drafts.delete(draftKey(null, id));
    }
    if (folder) {
      delete this.projects[folder]; this.#drafts.delete(draftKey(folder, null)); delete this.#pending[draftKey(folder, null)];
    }
    const keep = (r: Route) => r.folder !== folder && !gone.has(r.chat ?? -1);
    this.index = this.history.slice(0, this.index + 1).filter(keep).length - 1;
    this.history = this.history.filter(keep);
    this.changed();
  }
  async removeChat(c: Chat) {
    if (!await this.confirm('Delete this chat?', '“' + c.title + '” and its draft will be removed. Project files stay on disk.', 'Delete', true)) return;
    await this.flush();
    if (await this.do('delete_chat', { chat: c.id }) === undefined) return;
    if (this.chatId === c.id) await this.newChat();
    this.#prune([c.id]);
  }
  async forget(folder: string) {
    if (!await this.confirm('Remove this project?', base(folder) + ' and its chats will be removed from Alloy. Project files stay on disk.', 'Remove', true)) return;
    if (await this.do('forget_folder', { path: folder }) === undefined) return;
    this.folders = this.folders.filter(f => f !== folder);
    if (this.folder === folder) await this.selectProject(this.folders[0] ?? null);
    this.#prune(this.chats.filter(c => c.folder === folder).map(c => c.id), folder);
  }
  async branch(item: number) {
    const id = await this.do<number>('branch', { chat: this.chatId, item });
    if (!id) return;
    const r = await this.do<Snapshot>('chat', { id });
    if (r) { this.chats = [r.chat, ...this.chats]; await this.openChat(id); this.say('Branched into a new chat'); }
  }
  async edit(row: Row & { kind: 'user' }) {
    const chat = this.chatId;
    const full = await this.do<Message>('item', { id: row.id });
    if (full && chat === this.chatId) { this.draft = { text: full.text, images: full.images, videos: full.videos, files: full.files, plan: full.plan, editing: row.id }; this.focus(); }
  }
  async undo(task: number) {
    const chat = this.chatId;
    try {
      const changed = await invoke<string[]>('undo', { chat, task, force: false });
      if (changed.length) {
        if (!await this.confirm('Overwrite newer changes?', 'Undo will put back the earlier version of ' + changed.join(', ') + '.', 'Undo anyway', true)) return;
        await invoke('undo', { chat, task, force: true });
      }
      this.say('File changes undone');
      if (chat === this.chatId) await this.reload();
    } catch (e) { this.say(String(e), true); }
  }
  openFile(path: string) {
    const image = picturePath(path);
    if (image) { this.panel = { kind: 'image', path: image }; return; }
    void this.do('open_file', { folder: this.folder, path: path.replace(/:\d+(:\d+)?$/, '') });
  }
  async saveImage(id?: string) {
    if (!id) return;
    const path = await this.do<string | null>('save_image', {id});
    if (path) {
      this.savedImages[id] = path;
      this.say('Saved ' + base(path));
    }
  }
  async prepare(clip: Video) {
    const id = clip.id;
    if (clip.duration || this.videoStatus[id] && !this.videoStatus[id].error) return;
    this.videoStatus[id] = { progress: 'Preparing locally' };
    const channel = new Channel<string>(progress => {
      if (this.videoStatus[id] && !this.videoStatus[id].error) this.videoStatus[id].progress = progress;
    });
    try {
      const result = await invoke<Video>('analyze_video', { id, progress: channel });
      if (!this.videoStatus[id]) return;
      Object.assign(clip, result);
      delete this.videoStatus[id];
      this.changed();
    } catch (e) {
      if (this.videoStatus[id]) this.videoStatus[id] = { progress: 'Retry', error: String(e) };
    }
  }
  removeVideo(index: number) {
    const clip = this.draft.videos?.splice(index, 1)[0];
    if (!clip) return;
    const id = clip.id;
    if (this.panel?.kind === 'video' && this.panel.clip.id === id) this.panel = null;
    if (!clip.duration) {
      delete this.videoStatus[id];
      void this.do('cancel_video', { id, preview: false });
    }
    this.changed();
  }
  add(list: Attachment[] | undefined, target = this.draft) {
    for (const x of list ?? []) {
      if (x.error) this.say(x.error, true);
      else if (x.image) target.images.push(x.image.id);
      else if (x.video) {
        if ((target.videos?.length ?? 0) >= 4) { this.say('Attach up to four videos at a time.', true); continue; }
        target.videos ??= [];
        target.videos.push({ ...x.video, frames: [], duration: 0, transcript: '' });
        void this.prepare(target.videos.at(-1)!);
      }
      else if (x.file) target.files.push(x.file);
      else if (x.folder) void this.addFolder(x.folder);
    }
    this.changed();
  }
}

export interface Attachment { error?: string; image?: { id: string }; video?: Pick<Video, 'id' | 'name'>; file?: FileChip; folder?: string }
export const STRAPS = [['Copper', '#e89b6c'], ['Marigold', '#ecbb4b'], ['Moss', '#a3c56f'], ['Sky', '#7fbde0'], ['Coral', '#f08674'], ['Orchid', '#cfa0e0'], ['Mint', '#52d5a5']] as const;
export const app = new App();
export const base = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;
export const img = (id: string) => 'http://img.localhost/' + id;
export const money = (n: number) => n === 0 ? '$0.00' : n < .0005 ? '<$0.001' : '$' + n.toFixed(n < 1 ? 3 : 2);
export const secs = (ms: number) => { const s = Math.max(1, Math.round(ms / 1000)); return s < 60 ? s + 's' : Math.floor(s / 60) + 'm ' + s % 60 + 's'; };
export const effortName = (e: string) => ({ none: 'Off', off: 'Off', on: 'On', low: 'Low', medium: 'Medium', high: 'High', xhigh: 'Extra high', max: 'Max', minimal: 'Minimal' })[e] ?? e;
