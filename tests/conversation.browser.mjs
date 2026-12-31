// Run from the repository root with node tests/conversation.browser.mjs.
// Uses a clean headless browser profile and an in-memory bundle. No desktop app or dev server.
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { build } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { chromium } from 'playwright-core';

const bundle = await build({
  configFile: false, plugins: [svelte()], logLevel: 'error',
  build: {
    write: false, target: 'chrome120', minify: false,
    lib: { entry: 'tests/conversation.fixture.js', name: 'ConversationFixture', formats: ['iife'] },
  },
});
const files = [bundle].flat().flatMap(result => result.output);
const executablePath = [
  process.env.CHROME_PATH,
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
].find(p => p && existsSync(p));
const browser = await chromium.launch({ executablePath, headless: true });
try {
  const page = await browser.newPage({ viewport: { width: 900, height: 640 }, offline: true });
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  page.setDefaultTimeout(4000);
  await page.setContent('<main id="thread"></main><aside id="approval"></aside>');
  for (const file of files.filter(f => f.fileName.endsWith('.css'))) {
    await page.addStyleTag({ content: file.source });
  }
  await page.addStyleTag({ content:
    'body { display:flex; flex-direction:column; height:100vh; background:#0d1014; --thread-width:min(760px, calc(100vw - 48px)); }' +
    '#thread { display:flex; flex:1; flex-direction:column; min-height:0; }' +
    '#approval { width:var(--thread-width); margin-inline:auto; }',
  });
  await page.addScriptTag({ content: files.find(f => f.type === 'chunk').code });

  const el = selector => page.locator(selector);
  const frames = (n = 6) => page.evaluate(count => new Promise(resolve => {
    const next = () => --count === 0 ? resolve() : requestAnimationFrame(next);
    requestAnimationFrame(next);
  }), n);
  const show = async (...args) => {
    await page.evaluate(a => window.fixture.show(...a), args);
    await frames();
  };
  const last = () => page.evaluate(() => window.fixture.events.at(-1));
  const user = (id, text) => ({ kind: 'user', id, text, can_undo: true, files: [], images: [] });
  const reply = (id, text, fields = {}) => ({ kind: 'assistant', id, text, reasoning: 'PRIVATE', calls: [], ...fields });
  const tool = (id, name, label, fields = {}) => ({ kind: 'tool', id, name, label, text: 'Tool output', ok: true, images: [], ...fields });
  const checkNoLeak = async () => assert.doesNotMatch(await el('body').textContent(), /PRIVATE/);
  const edit = { path: 'src/auth.ts', created: false, added: 1, removed: 1,
    lines: [{ a: 10, b: null, t: '-', s: 'old()' }, { a: null, b: 10, t: '+', s: 'newer()' }] };

  // Empty chat and an in-flight turn transitioning to the final, grouped work row.
  assert.equal((await el('#thread').textContent()).trim(), '');
  const active = [
    user(1, 'Can you fix the login bug?'),
    reply(2, '<think>PRIVATE</think>Checking the session.', { calls: [{ id: 'check' }] }),
    tool(3, 'read_file', 'Read auth.ts'), tool(4, 'read_file', 'Read store.ts'),
    tool(5, 'edit_file', 'Edited auth.ts', { diff: edit }),
  ];
  const live = {
    phase: 'thinking', line: 'PRIVATE', since: Date.now(), asks: [], queued: [],
    subs: [{ call: 'check', task: 'Review session lifetime.', line: 'PRIVATE', state: 'running' }],
  };
  await show(10, active, live, '<think>PRIVATE');
  await checkNoLeak();
  await el('.activity .toggle').click();
  assert.equal(await el('.activity .toggle').getAttribute('aria-expanded'), 'true');
  await show(10, [...active, reply(6, 'Fixed. The app now keeps you signed in after a restart.\n\nAll 12 tests passed.', { elapsed_ms: 84_900 })]);
  const toggle = el('.activity .toggle');
  assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
  assert.equal((await toggle.innerText()).trim(), 'Worked for 1m 24s');
  assert.equal(await el('.tool').count(), 0);
  await toggle.focus();
  await page.keyboard.press('Space');
  assert.equal(await toggle.getAttribute('aria-expanded'), 'true');
  await el('.group summary').click();
  assert.equal(await last(), undefined);
  await el('.tool .head').first().click();
  assert.deepEqual(await last(), ['item', { id: 3 }]);
  assert.match(await el('.output').textContent(), /Tool output/);
  await el('.tool .head').last().click();
  assert.equal(await el('.diff .add').count(), 1);
  await el('.undo').click();
  assert.deepEqual(await last(), ['undo', 1]);
  await checkNoLeak();
  await show(11, [user(21, 'Plan a fix.'), reply(22, 'Review, implement and test.', { plan: true })]);
  await el('.plan button').click();
  assert.equal((await last())[1].plan, false);

  // The reader's anchor must survive a chat switch even with inaccurate estimates above it.
  const history = Array.from({ length: 240 }, (_, i) => [
    user(100 + i * 2, 'Question ' + i),
    reply(101 + i * 2, ('Line ' + i + '.\n\n').repeat((i % 7) + 1)),
  ]).flat();
  await show(12, history);
  assert.ok(await el('.slot').count() < 80, 'History was not virtualized');
  const box = el('.scroll');
  const gap = () => box.evaluate(b => b.scrollHeight - b.scrollTop - b.clientHeight);
  assert.ok(await gap() < 3, 'Newly opened history should start at its tail');
  await box.evaluate(b => b.scrollTop = b.scrollHeight * .42);
  await frames(12);
  const anchor = () => box.evaluate(b => {
    const top = b.getBoundingClientRect().top;
    const slot = [...b.querySelectorAll('.slot')].find(el => el.getBoundingClientRect().bottom > top);
    return [slot.dataset.entry, top - slot.getBoundingClientRect().top];
  });
  const before = await anchor();
  await show(13, [user(3, 'Different chat')]);
  await show(12, [...history, user(800, 'Sent in background')]);
  const after = await anchor();
  assert.equal(after[0], before[0]);
  assert.ok(Math.abs(after[1] - before[1]) < 3, 'Restored a different point in the message');
  await el('.jump').click();
  await frames();
  assert.ok(await gap() < 3, 'Jump to latest did not reach the bottom');
  await show(12, [...history, user(800, 'Sent in background')], live, 'Partial stream.\n\n'.repeat(60));
  assert.ok(await gap() < 3, 'Pinned streaming response should follow the bottom');
  await box.focus();
  await box.evaluate(b => b.addEventListener('scrollend', () => window.fixture.paged = true, { once: true }));
  await page.keyboard.press('PageUp');
  await page.waitForFunction(() => window.fixture.paged && !!document.querySelector('.jump'));
  const reading = await box.evaluate(b => b.scrollTop);
  await page.evaluate(() => window.fixture.app.liveText += 'Later stream.\n\n'.repeat(30));
  await frames();
  assert.ok(Math.abs((await box.evaluate(b => b.scrollTop)) - reading) < 3, 'Streaming moved the unpinned reader');
  await show(12, [
    ...history, user(800, 'Sent in background'),
    reply(801, 'Partial stream.\n\n'.repeat(60) + 'Later stream.\n\n'.repeat(30)),
    { kind: 'notice', level: 'warn', id: 802, text: 'Reply truncated.' },
  ]);
  assert.ok(Math.abs((await box.evaluate(b => b.scrollTop)) - reading) < 3, 'Finalizing the stream displaced the reader');
  assert.equal(await page.evaluate(() => window.fixture.app.scrollForChat().anchor), 'row-801');
  await checkNoLeak();

  // Many short code lines render far taller than the text-length estimate. The
  // first offset is within the overscan buffer. The second is well beyond it.
  const code = Array.from({ length: 220 }, (_, n) => 'n' + n).join('\n');
  const tall = [user(900, 'List the entries.'), reply(901, '~~~text\n' + code + '\n~~~'), ...history];
  await show(14, tall);
  await box.evaluate(b => b.scrollTop = 0);
  await frames();
  for (const offset of [650, 2400]) {
    await el('[data-entry="row-901"]').evaluate((node, y) => {
      const b = node.closest('.scroll');
      b.scrollTop += node.getBoundingClientRect().top - b.getBoundingClientRect().top + y;
    }, offset);
    await frames();
    const saved = await anchor();
    assert.equal(saved[0], 'row-901');
    assert.ok(Math.abs(saved[1] - offset) < 3, 'Did not reach the requested code line');
    await show(13, [user(3, 'Different chat')]);
    await show(14, tall);
    const restored = await anchor();
    assert.equal(restored[0], saved[0], 'Restoring a tall historical reply skipped the saved message');
    assert.ok(Math.abs(restored[1] - saved[1]) < 3, 'Restoring a tall historical reply displaced the reader');
  }

  // A narrow pane with a half-screen approval must keep the choices accessible.
  await page.setViewportSize({ width: 390, height: 480 });
  await show(20, [user(1, 'x'.repeat(220)), reply(2, 'Long text ' + 'y'.repeat(250))]);
  const folder = 'C:/projects/' + 'very-long-folder-name/'.repeat(6);
  const read = { id: 41, kind: 'read', title: 'Read outside the project', detail: 'Get-ChildItem ' + folder,
    warn: 'Read only · ' + folder, read_folder: folder, always: 'Must not appear' };
  const ask = (mode, prompt) => page.evaluate(([m, a]) => window.fixture.ask(m, a), [mode, prompt]);
  const ready = () => page.waitForFunction(() => performance.now() - window.fixture.born > 470);
  await page.evaluate(a => {
    window.fixture.ask('smart', a);
    document.querySelector('.ask .primary').click();
  }, read);
  assert.notEqual((await last())[0], 'decision', 'Approval guard did not ignore the initial click');
  assert.equal(await el('.ask .remember').count(), 0);
  assert.equal((await el('.ask .primary').innerText()).trim(), 'Allow once');
  await el('.grant input').check();
  assert.equal((await el('.ask .primary').innerText()).trim(), 'Allow for session');
  assert.ok(await el('.ask').evaluate(b => b.getBoundingClientRect().height <= innerHeight * .46 + 2));
  assert.ok(await el('.ask .primary').evaluate(b => b.getBoundingClientRect().bottom <= innerHeight));
  for (const selector of ['.ask', '.ask .body', '.scroll', '.bubble', '.answer']) {
    assert.ok(await el(selector).evaluate(b => b.scrollWidth <= b.clientWidth + 1), selector + ' overflowed');
  }
  await ready();
  await page.keyboard.press('Alt+a');
  assert.deepEqual((await last()).slice(0, 3), ['decision', 41, 'session_read']);

  await ask('smart', { ...read, id: 42, kind: 'command', title: 'Run command', detail: 'npm install' });
  assert.equal(await el('.ask input').count(), 0);
  await ready();
  await page.keyboard.press('Alt+r');
  await el('.ask .field').fill('Use installed tools.');
  await page.keyboard.press('Alt+a');
  assert.equal((await last())[1], 41, 'Approval shortcut should be blocked while rejecting');
  await page.keyboard.press('Enter');
  assert.deepEqual(await last(), ['decision', 42, 'deny', 'Use installed tools.']);

  await ask('ask', { id: 43, kind: 'edit', title: 'Edit file', diff: edit, always: 'Auto-approve edits this session' });
  assert.equal(await el('.ask .diff .ln').count(), 2);
  await el('.remember input').check();
  await ready();
  await el('.ask .primary').click();
  assert.deepEqual((await last()).slice(0, 3), ['decision', 43, 'always']);

  const path = 'C:/projects/example';
  await ask('smart', { ...read, id: 44, detail: 'Read ' + path + '/index.ts', read_folder: path, warn: 'Read only · ' + path + '/index.ts' });
  assert.match(await el('.ask .warn').textContent(), /index\.ts/);
  assert.equal(await el('.grant input').isChecked(), false, 'A previous session decision carried into a new request');
  await ready();
  await page.evaluate(() => window.fixture.app.overlay = 'settings');
  await page.keyboard.press('Alt+a');
  assert.equal((await last())[1], 43, 'A background prompt took a settings shortcut');
  await page.evaluate(() => window.fixture.app.overlay = null);
  for (const surface of ['panel', 'popover', 'file suggestions']) {
    await el('.ask .primary').focus();
    await page.evaluate(kind => {
      const cover = document.createElement('aside');
      cover.id = 'cover';
      cover.style.cssText = 'position:fixed;inset:0;width:100vw;height:100vh;z-index:10;background:#111';
      document.body.append(cover);
      if (kind === 'panel') window.fixture.app.panel = { kind: 'procs' };
      else if (kind === 'popover') { cover.popover = 'manual'; cover.showPopover(); }
    }, surface);
    await page.keyboard.press('Enter');
    assert.equal((await last())[1], 43, 'Focus remained on an actionable prompt behind the ' + surface);
    await page.keyboard.press('Alt+a');
    await page.keyboard.press('Alt+r');
    assert.equal((await last())[1], 43, 'A covered prompt was approved behind the ' + surface);
    assert.equal(await el('.ask .field').count(), 0, 'A covered prompt took focus behind the ' + surface);
    await page.evaluate(() => { window.fixture.app.panel = null; document.querySelector('#cover').remove(); });
  }
  await page.keyboard.press('Alt+r');
  await page.keyboard.press('Escape');
  assert.equal(await el('.ask .field').count(), 0);
  await el('.ask .primary').click();
  assert.deepEqual((await last()).slice(0, 3), ['decision', 44, 'allow']);
  assert.deepEqual(errors, []);
  console.log('Conversation UI passed. Empty state, privacy, grouped activity, undo, plan, 480-row and tall-message scroll restoration, streaming and covered approvals verified.');
} finally {
  await browser.close();
}
