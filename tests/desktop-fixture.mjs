/** Installed before app startup in a disposable browser context. Nothing is sent to Tauri. */
export function fixture() {
  const defaultFolder = 'C:\\Fixtures\\Northstar';
  const other = 'C:\\Fixtures\\Library';
  const paths = [defaultFolder, other, 'C:\\Fixtures\\Sandbox'];
  const model = {
    id: 'deepseek-ai/DeepSeek-V4.1-Flash-1214-abliterated', provider: 'near', remote_id: '', label: 'DeepSeek V4.1 Flash 1214',
    logo: '', owner: '', enabled: true, reasoning: 'effort', efforts: ['none','low','high','xhigh','max'],
    price_in: .3, price_cached: .006, price_out: 1.2, priced: true, images: true, context: 1048576,
  };
  const models = [
    model, { ...model, id: 'codex:gpt', remote_id: 'gpt-codex', label: 'GPT Codex', provider: 'codex', priced: false, context: 200000 },
    { ...model, id: 'claude:opus', remote_id: 'claude-opus', label: 'Claude Opus', provider: 'claude', priced: false },
    { ...model, id: 'moonshot/kimi', label: 'Kimi', reasoning: 'thinking', efforts: ['off', 'on'] },
    { ...model, id: 'other', label: 'Unlisted', enabled: false, reasoning: 'none', efforts: [], priced: false },
  ];
  const providers = [
    { id: 'near', name: 'NEAR AI Cloud', kind: 'api', base: 'https://example.invalid/v1' },
    { id: 'codex', name: 'ChatGPT', kind: 'codex', base: '' },
    { id: 'claude', name: 'Claude Code', kind: 'claude', base: '' },
  ];
  const titles = [
    'Keep users signed in after restart', 'Review the search flow', 'Keyboard shortcuts on Windows', 'Update navigation icons',
    'Notes on the March release', 'Migrate saved preferences', 'Investigate the empty state', 'Improve dark mode contrast',
    'Test profile image uploads', 'Account settings on mobile', 'Measure cold start performance', 'Add offline mode',
    'Windows packaging checks', 'Review domain routing', 'Refresh the local index', 'Refine autocomplete',
  ];
  const chats = titles.map((title, i) => ({
    id: i + 1, title, folder: i > 13 ? other : defaultFolder, model: models[[0,2,1,1,0,3][i%6]].id,
    effort: 'high', cost: i === 0 ? .084 : 0, context: i === 0 ? 398458 : 31800, updated: Date.now() - 60000 * (i+1) ** 2 * 2,
    running: false, waiting: false,
  }));
  const db = JSON.parse(localStorage.getItem('test-fixture') || 'null') || {
    version: '0.3.1', folders: paths, chats, keys: { 'near-api-key': true }, procs: [], glass: true,
    mcp: { servers: [], info: [] }, settings: {
      providers, models, model: model.id, effort: 'high', vision_model: null, search_provider: 'brave', instructions: '',
      task_limit: null, compact_at: 200000, command_timeout: 120, colors: { [paths[1]]: 1, [paths[2]]: 4 }, appearance: null,
    },
    desktop: { projects: { [defaultFolder]: { chat: null } }, pins: [2], archive: [12], notices: { 3: 'unread', 10: 'error', 16: 'unread' } },
  };
  const calls = [], modes = {}, callbacks = new Map(), live = {};
  if (new URL(location.href).searchParams.has('fresh')) {
    db.folders = []; db.chats = []; db.desktop = {}; db.keys = {};
    db.settings.model = db.settings.models[0].id;
    db.settings.appearance = null;
  }
  if (new URL(location.href).searchParams.has('projects')) {
    db.folders = ['C:\\Users\\Me\\Desktop\\Sketchbook','C:\\Github\\Northstar','D:\\Studio\\Desktop Client',
      'C:\\Users\\Me\\Desktop\\Sandpit','C:\\Github\\Library'];
    db.settings.colors = Object.fromEntries(db.folders.map((f,i)=>[f,[3,6,2,1,0][i]]));
    const folder = db.folders[1];
    db.desktop = { folder, projects: { [folder]: {chat:null} } };
    db.chats.forEach((c,i) => c.folder = db.folders[i<5 ? i : 1]);
  }
  const user = (id, text) => ({ id, kind: 'user', text, files: [], images: [], plan: false, at: Date.now(), undone: false, steer: false });
  const reply = (id, text, elapsed_ms) => ({ id, kind: 'assistant', text, calls: [], think_ms: 0, plan: false, stopped: false, elapsed_ms });
  const rows = [
    user(1, 'Can you fix the login bug?'),
    { ...reply(2, 'I’ll check how the session is restored.', null), calls: [{ id: 't1' }] },
    { id: 3, kind: 'tool', call: 't1', name: 'read_file', label: 'Read session.ts', text: null, ok: true, diff: null, ms: 56, images: [], cost: 0 },
    { ...reply(4, '', null), calls: [{ id: 't2' }] },
    { id: 5, kind: 'tool', call: 't2', name: 'run_command', label: 'Ran npm test', text: null, ok: true, ms: 2450, diff: null, images: [], cost: 0 },
    reply(6, 'Fixed. The app now keeps you signed in after a restart.\n\nAll 12 tests passed.', 84000),
    user(7, 'What was causing it?'),
    reply(8, 'The app checked your session before it finished loading.', null),
  ];
  let emitted = 0, channel;
  const emit = e => channel.onmessage(e);
  const save = () => { localStorage.setItem('test-fixture', JSON.stringify(db)); };
  function update(id, data) {
    const row = db.chats.find(x => x.id === id);
    Object.assign(row, data);
    emit({ type: 'chat', chat: { ...row } });
  }
  window.fixture = {
    db, calls, emit, update, modes, paths,
    approval(id) {
      const ask = { id: 11, call: 't9', kind: 'read', title: 'Read outside the project', detail: 'Get-ChildItem C:\\Fixtures\\Archive',
        warn: null, always: null, diff: null, read_folder: 'C:\\Fixtures\\Archive' };
      live[id] = { seq: 1, phase: 'asking', line: 'Read folder', text: '', since: Date.now() - 5500, think_ms: 0, asks: [ask], queued: [], steps: [], subs: [] };
      update(id, { running: true, waiting: true });
      emit({ type: 'state', chat: id, live: live[id] });
      emit({ type: 'asked', chat: id });
    },
    done(id, outcome = 'done') {
      delete live[id]; update(id, { running: false, waiting: false });
      emit({ type: 'done', chat: id, title: 'Done', outcome });
    },
  };
  const allowance = [{ label: '5 hours', remaining_percent: 72, resets_at: Date.now() + 3600000 }];
  const summary = id => ({ prompt: 112310, completion: 49923, cached: 93022, known: true, estimated: false, limits: db.chats.find(c => c.id === id)?.model === 'codex:gpt' ? window.fixture.allowance ?? allowance : [] });
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
    transformCallback(fn) { callbacks.set(++emitted, fn); return emitted; }, unregisterCallback(id) { callbacks.delete(id); },
    async invoke(cmd, args = {}) {
      calls.push({ cmd, args: cmd === 'boot' ? {} : args });
      if (cmd === 'plugin:window|is_maximized') return !!window.fixture.maximized;
      if (cmd === 'plugin:event|listen') {
        if (args.event === 'tauri://resize') window.fixture.resize = () => callbacks.get(args.handler)?.({payload:{width:innerWidth,height:innerHeight}});
        return ++emitted;
      }
      if (cmd.startsWith('plugin:')) return false;
      switch (cmd) {
        case 'boot': channel = args.events; return structuredClone(db);
        case 'show': return null;
        case 'prepare_update': {
          if (window.fixture.updateError) throw window.fixture.updateError;
          if (!window.fixture.nextVersion) return null;
          args.progress.onmessage(42);
          if (window.fixture.holdUpdate) await new Promise(resolve => window.fixture.finishUpdate = resolve);
          return window.fixture.nextVersion;
        }
        case 'install_update': throw 'Test installer launch blocked.';
        case 'pick_folder': return defaultFolder;
        case 'chat': {
          if (window.fixture.failChat === args.id) throw 'The test database is busy.';
          const chat = db.chats.find(c => c.id === args.id);
          const items = chat.id === 8 ? Array.from({ length: 60 }, (_, i) => [user(i*2+1, 'Question ' + i), reply(i*2+2, 'Answer for step ' + i + '. ' + 'Some readable text. '.repeat(5))]).flat() : rows;
          return structuredClone({ chat, items, live: live[args.id] ?? null, mode: modes[args.id] ??= db.settings.ask_by_default ? 'ask' : db.settings.review_by_default ? 'ai_review' : 'smart', usage: { ...summary(args.id), providers: window.fixture.sources } });
        }
        case 'item': return { ...rows.find(r => r.id === args.id), args: {}, text: '12 tests passed' };
        case 'usage': return summary(args.chat);
        case 'refresh_limits': return allowance;
        case 'agents_get': return null;
        case 'save_settings': db.settings = structuredClone(args.settings); save(); return { ...db.keys };
        case 'save_desktop':
          if (window.fixture.failSave) throw 'Unable to save drafts.';
          db.desktop = args.desktop; save(); return null;
        case 'set_mode': return modes[args.chat] = args.mode;
        case 'set_model': update(args.chat, { model: args.model, effort: args.effort }); return null;
        case 'answer': window.fixture.done(args.chat); return null;
        case 'read_folders': return ['C:\\Fixtures\\Archive'];
        case 'allows': return [['C:\\Fixtures', 'command', 'git status']];
        case 'revoke_read': case 'disallow': case 'agents_set': return null;
        case 'search_chats': return args.text === 'restart search' ? [1] : [];
        case 'rename': update(args.chat, { title: args.title }); return null;
        case 'discover': {
          if (args.provider === 'claude') throw 'Sign in with Claude Code, then try again.';
          return { models: [{ ...model, id: args.provider + ':demo', provider: args.provider, remote_id: 'fixture/demo', label: 'Fixture model', enabled: false, reasoning: 'none', efforts: [] }],
            limits: [], status: 'Models loaded' };
        }
        case 'manual_model': return { ...model, label: args.exact, efforts: [], reasoning: 'none', images: false, context: 0 };
        case 'find_files': return ['lib/main.ts','lib/views.ts'];
        case 'add_project_file': return {file: {name: args.path, text: 'fixture'}};
        case 'pick_files': return [{ file: { name: 'fixture.txt', text: 'a short text file' } }];
        case 'git_status': return { repo: false, branch: '', files: [] };
        default: throw new Error('Unmocked test command ' + cmd);
      }
    },
  };
}
