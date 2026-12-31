// Isolated component test. The browser has no Tauri host, network or microphone.
import assert from 'node:assert/strict';
import path from 'node:path';
import { chromium } from 'playwright-core';
import { build } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const root = path.resolve(import.meta.dirname, '..');
const entry = path.join(root, 'tools', 'dictation-fixture.js').replaceAll('\\', '/');
const result = await build({
  root, configFile: false, logLevel: 'error',
  plugins: [svelte(), {
    name: 'dictation-fixture',
    resolveId: id => id.endsWith('dictation-fixture.js') ? entry : null,
    load: id => !id.endsWith('dictation-fixture.js') ? null : `
      import { mount, unmount } from 'svelte';
      import Composer from '../ui/parts/Composer.svelte';
      import { app } from '../ui/lib/app.svelte';
      import '../ui/app.css';
      window.app = app;
      app.folder = 'Fixture';
      app.settings = {
        model: 'test',
        providers: [{ id: 'local', kind: 'claude', name: 'Test' }],
        models: [{ id: 'test', label: 'Test', provider: 'local', enabled: true, reasoning: 'none', efforts: [] }],
      };
      app.draft.files = [{ name: 'example.txt', text: 'preserve this attachment' }];
      window.commands = [];
      window.__TAURI_INTERNALS__ = {
        transformCallback: () => 1,
        invoke(command, args) {
          window.commands.push([command, args.id, args.discard]);
          if (command === 'dictate') return new Promise((resolve, reject) => {
            window.session = { ...args, resolve, reject };
          });
        }
      };
      const component = mount(Composer, { target: document.body });
      window.dispose = () => unmount(component);
    `
  }],
  build: { write: false, lib: { entry, name: 'DictationTest', formats: ['iife'] } },
});
const output = (Array.isArray(result) ? result[0] : result).output;
const js = output.find(part => part.type === 'chunk').code;
const css = output.find(part => part.fileName.endsWith('.css')).source;
const browser = await chromium.launch({ channel: 'chrome', headless: true });
try {
  const page = await browser.newPage({ viewport: { width: 640, height: 440 } });
  const errors = [];
  page.on('pageerror', err => errors.push(String(err)));
  page.setDefaultTimeout(4_000);
  await page.route('**/*', route => route.request().isNavigationRequest()
    ? route.fulfill({ contentType: 'text/html', body: '<!doctype html><body></body>' })
    : route.abort());
  await page.goto('http://localhost/dictation');
  await page.addStyleTag({ content: css });
  await page.addScriptTag({ content: js });
  const mic = page.getByRole('button', { name: 'Dictate offline in English' });
  const send = page.getByRole('button', { name: 'Send', exact: true });
  const draft = page.getByRole('textbox', { name: 'Message', exact: true });
  const stop = page.getByRole('button', { name: 'Stop and insert dictation' });
  const record = async () => {
    await mic.click();
    await page.evaluate(() => session.events.onmessage({ transcribing: false, seconds: 65, level: 0.6 }));
    await stop.waitFor();
    assert.equal((await stop.innerText()).trim(), '1:05');
    assert.ok(await send.isEnabled());
  };
  assert.equal((await mic.boundingBox()).width, 30);
  // Exercise the guard even if the click precedes the DOM update for a pending send.
  await mic.evaluate(el => { app.sending = true; el.click(); });
  assert.ok(await mic.isDisabled());
  assert.deepEqual(await page.evaluate(() => commands), []);
  await page.evaluate(() => { app.sending = false; });
  assert.ok(await mic.isEnabled());
  await draft.fill('please review now');
  await draft.evaluate(el => el.setSelectionRange(7, 13));
  await record();
  await draft.press('Enter');
  await stop.click();
  assert.deepEqual(await page.evaluate(() => commands.at(-1)), ['end_dictation', await page.evaluate(() => session.id), false]);
  await page.evaluate(() => session.resolve('  editable text '));
  await mic.waitFor();
  assert.equal(await draft.inputValue(), 'please editable text now');
  assert.equal(await page.evaluate(() => app.draft.files[0].name), 'example.txt');
  assert.ok(await send.isEnabled());

  await record();
  await page.keyboard.press('Escape');
  assert.equal(await page.evaluate(() => commands.at(-1)[2]), true);
  await page.evaluate(() => session.resolve('must not appear after cancel'));
  await mic.waitFor();
  assert.equal(await draft.inputValue(), 'please editable text now');

  // An immediate dismissal can arrive before native microphone setup completes.
  await mic.click();
  await page.getByRole('button', { name: 'Discard dictation' }).click();
  await page.evaluate(() => {
    session.events.onmessage({ transcribing: false, seconds: 0, level: 0 });
    session.resolve('discarded during startup');
  });
  await mic.waitFor();
  assert.equal(await draft.inputValue(), 'please editable text now');
  assert.equal(await page.evaluate(() => commands.at(-1)[2]), true);

  // Modals make the real workspace inert. The microphone must stop immediately
  // and a late result must stay discarded even after the modal closes.
  for (const modal of ['settings', 'palette', 'dialog']) {
    if (modal === 'palette') await mic.click(); // still opening
    else await record();
    if (modal === 'dialog') await stop.click(); // already transcribing
    await page.evaluate(kind => {
      if (kind === 'dialog') void app.confirm('Confirm', 'Test dialog', 'OK');
      else app.overlay = kind;
    }, modal);
    assert.deepEqual(await page.evaluate(() => commands.at(-1)), ['end_dictation', await page.evaluate(() => session.id), true]);
    await page.evaluate(() => {
      app.dialog?.done(false);
      app.overlay = null;
      session.resolve('discarded while the composer was covered');
    });
    await mic.waitFor();
    assert.ok(await mic.isEnabled());
    assert.equal(await draft.inputValue(), 'please editable text now');
  }

  await record();
  await page.evaluate(() => {
    window.dispatchEvent(new Event('pagehide'));
    session.resolve('discarded after hiding');
  });
  await mic.waitFor();
  assert.equal(await draft.inputValue(), 'please editable text now');
  assert.equal(await page.evaluate(() => commands.at(-1)[2]), true);

  await record();
  await page.evaluate(() => {
    app.draft = { ...app.draft, text: 'another chat' };
    session.resolve('must not appear in another chat');
  });
  await mic.waitFor();
  assert.equal(await page.evaluate(() => app.draft.text), 'another chat');
  await mic.click();
  await page.evaluate(() => session.reject('Microphone unavailable.'));
  await mic.waitFor();
  assert.deepEqual(await page.evaluate(() => ({ ...app.toast })), { text: 'Microphone unavailable.', bad: true });

  await page.evaluate(() => {
    window.sent = [];
    app.send = async () => window.sent.push(app.draft.text);
    app.draft.text = '';
  });
  await record();
  await send.click();
  assert.ok(await send.isDisabled());
  await page.evaluate(() => session.resolve('send this once'));
  await mic.waitFor();
  assert.deepEqual(await page.evaluate(() => sent), ['send this once']);
  await record();
  await send.click();
  await page.evaluate(() => session.resolve('  '));
  await mic.waitFor();
  assert.deepEqual(await page.evaluate(() => sent), ['send this once']);

  // Typing or changing permissions while the local recognizer finishes must
  // keep the new draft editable. Moving the caret alone preserves its old spot.
  await record();
  await send.click();
  await draft.fill('Updated draft');
  await page.evaluate(() => session.resolve('with dictation'));
  await mic.waitFor();
  assert.equal(await draft.inputValue(), 'Updated draft with dictation');
  await record();
  await send.click();
  await page.evaluate(() => { app.draft.plan = !app.draft.plan; session.resolve('plan only'); });
  await mic.waitFor();
  assert.deepEqual(await page.evaluate(() => sent), ['send this once']);
  assert.match(await draft.inputValue(), /plan only/);
  await draft.fill('just now');
  await draft.evaluate(el => el.setSelectionRange(5, 5));
  await record();
  await send.click();
  await draft.evaluate(el => el.setSelectionRange(0, 0));
  await page.evaluate(() => session.resolve('right'));
  await mic.waitFor();
  assert.deepEqual(await page.evaluate(() => sent), ['send this once', 'just right now']);

  await record();
  await page.evaluate(() => window.dispose());
  assert.equal(await page.evaluate(() => commands.at(-1)[2]), true);
  assert.ok(await page.evaluate(() => commands.every(([cmd]) => ['dictate', 'end_dictation'].includes(cmd))));
  assert.deepEqual(errors, []);
  console.log('Passed dictation controls, pending send, editable text, modal cancellation, draft isolation, errors and teardown.');
} finally {
  await browser.close();
}
