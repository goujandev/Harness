// Browser-only component fixture. Never initialize Tauri, read desktop state, or call a provider.
import { flushSync, mount, unmount } from 'svelte';
import { app } from '../ui/lib/app.svelte.ts';
import Conversation from '../ui/parts/Conversation.svelte';
import Approval from '../ui/parts/Approval.svelte';
import '../ui/app.css';

const events = [];
const fullRows = new Map();
app.changed = () => {};
app.answer = (ask, choice, why) => events.push(['decision', ask.id, choice, why]);
app.undo = id => events.push(['undo', id]);
app.send = msg => events.push(['send', msg]);
app.do = async (command, args) => {
  events.push([command, args]);
  if (command === 'item') return fullRows.get(args.id);
};

mount(Conversation, { target: document.querySelector('#thread') });
let approval;
window.fixture = {
  app, events,
  show(id, rows, live = null, liveText = '') {
    flushSync(() => {
      app.chatId = id;
      app.rows = rows.map(row => {
        fullRows.set(row.id, row);
        return row.kind === 'tool' ? { ...row, args: null, text: null } : row;
      });
      app.live = live;
      app.liveText = liveText;
    });
  },
  ask(mode, ask) {
    if (approval) unmount(approval);
    app.mode = mode;
    approval = mount(Approval, { target: document.querySelector('#approval'), props: { ask } });
    flushSync();
    this.born = performance.now();
  },
};
