/** Exercise only the non-shipping Tauri QA build, with its own WebView, DB and in-memory credentials.
 * The WebView2 test transport follows https://playwright.dev/docs/webview2.
 */
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs/promises';
import { createServer } from 'node:http';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { setTimeout as delay } from 'node:timers/promises';
import { chromium } from 'playwright-core';

const root = path.resolve(import.meta.dirname, '..'), target = path.join(root, 'target');
const testApp = path.join(target, 'debug', 'alloy.exe');
const product = execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
  "(Get-Item -LiteralPath 'target/debug/alloy.exe').VersionInfo.ProductName"], { cwd: root, windowsHide: true, encoding: 'utf8' });
assert.equal(product.trim(), 'Alloy Desktop Test', 'First build the test-only binary with npm run build:qa');
const data = await fs.mkdtemp(path.join(target, 'windows-suite-'));
const project = path.join(data, 'Northstar'), other = path.join(data, 'Library'), shots = path.join(target, 'native-checks');
for (const dir of [project, other, shots]) await fs.mkdir(dir, {recursive:true});
await fs.writeFile(path.join(other,'book.txt'),'Chapter one');
await fs.writeFile(path.join(project,'notes.txt'),'Original copy');
const requests = [], replies = [], errors = [];
let apiError;
const api = createServer(async (req, res) => {
  try {
    assert.equal(req.headers.authorization, 'Bearer fixture-only');
    if (req.url === '/v1/models') {
      res.writeHead(200, {'Content-Type':'application/json'});
      res.end(JSON.stringify({data: [{id:'deepseek-ai/private'}, {id:'private-alt', context_length:32000}]}));
      return;
    }
    assert.equal(req.url, '/v1/chat/completions');
    const data = [];
    for await (const chunk of req) data.push(chunk);
    const body = JSON.parse(Buffer.concat(data).toString('utf8'));
    requests.push(body);
    const reply = replies.shift();
    assert.ok(reply, 'Unexpected request');
    if (reply.httpError) {
      res.writeHead(401, {'Content-Type':'application/json'});
      res.end(JSON.stringify({error:{message:'The key is invalid.'}}));
      return;
    }
    if (reply.message) {
      res.writeHead(200, {'Content-Type':'application/json'});
      res.end(JSON.stringify({choices:[{message:reply.message,finish_reason:'stop'}],
        usage:{prompt_tokens:1200,completion_tokens:400}}, null, 2));
      return;
    }
    const delta = typeof reply === 'string' ? { content: reply } : reply.delta ?? reply;
    res.writeHead(200, {'Content-Type':'text/event-stream','Cache-Control':'no-cache','Connection':'close'});
    for (const event of [
      {choices:[{delta:{reasoning_content:'PRIVATE FIXTURE THOUGHT'}}]},
      {choices:[{delta}]},
      {choices:[{delta:{},finish_reason:delta.content ? 'stop' : 'tool_calls'}],usage:reply.omitUsage ? undefined : {prompt_tokens:1200,completion_tokens:400}},
    ]) res.write('data: ' + JSON.stringify(event) + '\n\n');
    res.end('data: [DONE]\n\n');
  } catch(e) { apiError = e; res.writeHead(400); res.end(); }
});
const listen = server => new Promise(resolve => server.listen(0, '127.0.0.1', () => resolve(server.address().port)));
const port = await listen(api);
const exact = 'deepseek-ai/private';
const legacy = {
  providers: [{id:'near',name:'Local fixture',base:'http://127.0.0.1:' + port + '/v1'}],
  models: [{ id: exact, provider:'near',label:'Project assistant',context:128000,price_in:1,price_out:3,price_cached:.1,images:true,efforts:['low','high'] }],
  model: exact, effort:'high', vision_model:null, search_provider:'brave', instructions:'', task_limit:null, compact_at:100000, command_timeout:10, colors:{},
};
// Before per-project preferences existed, the most recent chat could differ from the global default.
legacy.models.push({ ...legacy.models[0], id:'global-only', label:'Different default' });
legacy.model = 'global-only';
const dbPath = path.join(data, 'harness.db');
const db = new DatabaseSync(dbPath);
db.exec(`CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE folders(path TEXT PRIMARY KEY, opened INTEGER NOT NULL);
CREATE TABLE chats(id INTEGER PRIMARY KEY AUTOINCREMENT, folder TEXT NOT NULL, title TEXT NOT NULL, updated INTEGER NOT NULL,
 model TEXT NOT NULL, effort TEXT NOT NULL, cost REAL NOT NULL DEFAULT 0, context INTEGER NOT NULL DEFAULT 0);
CREATE TABLE items(id INTEGER PRIMARY KEY AUTOINCREMENT, chat INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE, data TEXT NOT NULL);`);
db.prepare('INSERT INTO settings VALUES(?,?)').run('app',JSON.stringify(legacy));
db.prepare('INSERT INTO folders VALUES(?,?)').run(project,Date.now());
db.prepare('INSERT INTO folders VALUES(?,?)').run(other,Date.now()-4000);
db.prepare('INSERT INTO chats VALUES(?,?,?,?,?,?,?,?)').run(1,project,'Earlier conversation',Date.now()-5000,exact,'high',.084,28000);
const add = db.prepare('INSERT INTO items(chat,data) VALUES(1,?)');
add.run(JSON.stringify({kind:'user',text:'Restore an existing session',at:Date.now()-5000}));
add.run(JSON.stringify({kind:'assistant',text:'Welcome back.',reasoning:'PRIVATE OLDER THOUGHT',think_ms:300,calls:[]}));
db.close();

let child, browser, page;
async function until(check, label, timeout=10000) {
  const end = Date.now()+timeout;
  do {
    if (await check()) return;
    await delay(80);
  } while (Date.now() < end);
  throw new Error('Timed out waiting for ' + label);
}
async function launch(scale = 1) {
  const probe = createServer();
  const cdpPort = await listen(probe);
  await new Promise(resolve => probe.close(resolve));
  child = spawn(testApp, [], {
    cwd: data, stdio:['ignore','pipe','pipe'], windowsHide: true, env: {
      ...process.env, HARNESS_DATA:data, WEBVIEW2_USER_DATA_FOLDER:path.join(data,'webview'),
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-address=127.0.0.1 --remote-debugging-port=' + cdpPort + ' --force-device-scale-factor=' + scale,
    },
  });
  child.stderr.on('data', m => { if (!String(m).includes('DevTools listening')) console.log('QA host:',String(m).slice(0,500)); });
  const url = 'http://127.0.0.1:' + cdpPort;
  await until(async () => {
    if (child.exitCode != null) throw new Error('QA app exited with code ' + child.exitCode);
    try { return (await (await fetch(url + '/json/list')).json()).some(t => t.url.startsWith('http://tauri.localhost/')); }
    catch { return false; }
  },'dedicated QA WebView2',22000);
  browser = await chromium.connectOverCDP(url);
  // The target may be listed on the CDP endpoint just before its initial
  // about:blank navigation commits in the page object.
  await until(() => {
    page = browser.contexts().flatMap(c=>c.pages()).find(p => !p.isClosed() && p.url().startsWith('http://tauri.localhost/'));
    return !!page;
  }, 'isolated page navigation');
  page.setDefaultTimeout(7500);
  page.on('pageerror', e => { errors.push(String(e)); console.error('Page error', e); });
  page.on('console', m => { if (m.type() === 'error') { errors.push(m.text()); console.error('Console', m.text().slice(0,200)); } });
  await page.waitForSelector('#composer');
  await page.waitForFunction(() => document.querySelector('.art')?.dataset.painted);
  console.log('QA WebView2', await page.evaluate(() => [innerWidth,innerHeight,devicePixelRatio,document.querySelector('.art').dataset.painted]));
}
const button = name => page.getByRole('button',{name,exact:true}).first();
const click = name => button(name).click();
const menu = async (label, text) => {
  await click(label);
  await page.locator('.pop:popover-open .choice').filter({ hasText:text }).first().click();
};
const assertText = async s => page.getByText(s,{exact:true}).first().waitFor();
const invoke = async (cmd, args = {}) => page.evaluate(([cmd,args]) => window.__TAURI_INTERNALS__.invoke(cmd,args),[cmd,args]);
const shot = async name => {
  await delay(300);
  await page.screenshot({path:path.join(shots,name+'.png'),timeout:4000});
};
let counter=0;
const call = (name,args) => ({tool_calls:[{index:0,id:'call-'+(++counter),function:{name,arguments:JSON.stringify(args)}}]});
const send = async text => { await page.locator('#composer').fill(text); await click('Send'); };
const visible = () => invoke('plugin:window|is_visible',{label:'main'});
async function quit() {
  if (child?.exitCode == null && page && !page.isClosed()) await invoke('quit_app').catch(()=>{});
  if (child && child.exitCode == null) {
    try { await until(() => child.exitCode !== null, 'test shutdown', 4500); }
    catch { child.kill(); }
  }
  await browser?.close().catch(()=>{});
  browser = undefined;
}
async function verifyAIReview() {
  const file = path.join(project, 'review.txt');
  await fs.writeFile(file, 'Original copy');
  await click('Settings');
  await click('Permissions');
  const reviewer = page.getByLabel('Reviewer model', {exact:true});
  await reviewer.selectOption('global-only');
  const effort = page.getByLabel('Reviewer reasoning effort', {exact:true});
  await effort.selectOption('low');
  await click('Close settings');
  await menu('Permissions for this chat', 'AI Review');
  await button('Permissions for this chat').getByText('AI Review').waitFor();
  const start = requests.length;
  const edit = (find, replace) => call('edit_file', {path:'review.txt', find, replace});
  replies.push(edit('Original', 'Updated'), JSON.stringify({decision:'approve', reason:'Matches the requested revision.'}), 'Reviewed edit completed.');
  await send('Replace Original with Updated in review.txt.');
  await assertText('Reviewed edit completed.');
  assert.equal(await fs.readFile(file, 'utf8'), 'Updated copy');
  assert.equal(requests.length, start + 3);
  assert.deepEqual(requests.slice(start).map(r => r.model), [exact, 'global-only', exact]);
  const review = requests[start + 1];
  assert.equal(review.reasoning_effort, 'low');
  assert.equal(review.tools, undefined);
  assert.equal(review.messages.length, 2);
  assert.doesNotMatch(JSON.stringify(review.messages), /PRIVATE FIXTURE|Chapter one/);
  assert.doesNotMatch(JSON.stringify(requests.at(-1).messages), /Interrupted before|Matches the requested revision/);
  assert.equal(await page.locator('.ask').count(), 0);
  await page.locator('.activity .toggle').last().click();
  const details = page.locator('details.review').last();
  await details.locator('summary').click();
  assert.match(await details.innerText(), /Approved/);
  assert.match(await details.innerText(), /Matches the requested revision/);
  assert.match(await details.innerText(), /Different default/);
  assert.match(await details.innerText(), /\$0\.002/);
  await page.locator('.activity .toggle').last().click();
  replies.push(edit('Updated','Unrelated'), JSON.stringify({decision:'deny',reason:'Outside the requested scope.'}), 'Reviewer blocked the change.');
  await send('Check whether this change is needed.');
  await assertText('Reviewer blocked the change.');
  assert.match(requests.at(-1).messages.at(-1).content, /AI Review denied/);
  assert.equal(await fs.readFile(file, 'utf8'), 'Updated copy');
  replies.push(edit('Updated','Fallback'), {httpError:true}, 'Manual fallback declined.');
  await send('Consider another revision to review.txt.');
  await page.locator('.ask').waitFor();
  assert.match(await page.locator('.ask').innerText(), /reviewer could not answer/i);
  assert.equal(await page.locator('.ask .remember').count(), 0);
  assert.equal(await fs.readFile(file, 'utf8'), 'Updated copy');
  await click('Reject');
  await page.locator('.ask button[type=submit]').click();
  await assertText('Manual fallback declined.');
  assert.equal(await fs.readFile(file, 'utf8'), 'Updated copy');
  const snapshot = await invoke('chat', {id:2});
  assert.equal(snapshot.mode, 'ai_review');
  assert.deepEqual(snapshot.items.filter(i => i.kind === 'review').map(i => i.decision), ['approve','deny','ask']);
  await menu('Permissions for this chat', 'Smart Auto');
  await button('Permissions for this chat').getByText('Smart Auto').waitFor();
  console.log('PASS AI Review model routing, one-time approval, denial, unavailable reviewer, activity and cost through native IPC.');
}

async function verifyMedia(png) {
  const fixtures = path.join(root,'src-tauri','tests','fixtures');
  const svg = await fs.readFile(path.join(fixtures,'bee.svg'),'utf8');
  const clip = path.join(fixtures,'recording.mp4');
  await click('New chat');
  assert.match(await button('Permissions for this chat').textContent(), /Smart Auto/);
  const from = requests.length;
  replies.push('Dictation sent exactly once.');
  await click('Dictate offline in English');
  await button('Stop and insert dictation').waitFor();
  await click('Send');
  await page.getByText('Dictation sent exactly once.', {exact:true}).first().waitFor({timeout:30000});
  assert.equal(requests.length,from+1);
  assert.match(JSON.stringify(requests.at(-1).messages.at(-1)),/what your country can do for you/i);
  assert.equal(await page.locator('#composer').inputValue(),'');
  console.log('PASS The dictation arrow transcribed and sent exactly once.');

  await menu('Permissions for this chat','Full Access');
  await click('Enable Full Access');
  await button('Permissions for this chat').getByText('Full Access').waitFor();
  replies.push(call('run_command',{command:'Write-Output "local fixture"'}), 'The command completed.');
  await send('Print a test message.');
  await assertText('The command completed.');
  assert.ok(requests.at(-1).messages.at(-1).content.includes('local fixture'));
  assert.equal(await page.locator('.ask').count(),0);
  await click('New chat');
  assert.match(await button('Permissions for this chat').textContent(), /Smart Auto/);
  // Reopen the same chat with a fresh process. User-chosen elevated access
  // is never a saved preference, even after a successful command.
  await quit();
  await launch(1);
  await page.locator('button.chat').filter({hasText:/fellow Americans|your country/i}).first().click();
  await assertText('The command completed.');
  await button('Permissions for this chat').getByText('Smart Auto').waitFor();
  await click('Settings');
  await click('Connections');
  await page.getByLabel('API key',{exact:true}).fill('fixture-only');
  await click('Save key');
  await assertText('Saved');
  await click('Close settings');
  await click('New chat');
  console.log('PASS Explicit Full Access permits a local command, stays in its own chat and clears on restart.');

  replies.push(call('write_file',{path:'bee.svg',content:svg}), 'Here’s [your bee](bee.svg). I saved it in the project folder.');
  await send('Draw a honeybee on a warm yellow background.');
  // SVG is outside Smart Auto’s allow-list of source file extensions.
  await page.locator('.ask').waitFor();
  await click('Approve');
  const result = button('Preview bee.svg');
  await result.waitFor();
  await page.waitForFunction(()=>document.querySelector('.gallery img')?.naturalWidth > 100);
  assert.equal(await page.locator('.gallery figure').count(),1);
  assert.equal((await page.locator('.gallery .location').innerText()).toLowerCase(),path.join(project,'bee.svg').toLowerCase());
  await shot('generated');
  await result.click();
  const aside = page.locator('aside[aria-label="Image"]');
  await page.waitForFunction(()=>document.querySelector('aside .image img')?.naturalWidth > 0);
  await page.locator('button.chat').filter({hasText:'Draw a honeybee'}).first().waitFor();
  await page.mouse.move(12,300);
  await page.locator('.toast > div').waitFor({state:'hidden'});
  await shot('preview-wide');
  const initialWidth = await page.evaluate(()=>innerWidth);
  await page.keyboard.press('Control+=');
  await page.keyboard.press('Control+=');
  await page.keyboard.press('Control+=');
  await page.waitForFunction(w=>innerWidth<w*.8,initialWidth);
  await page.locator('button.chat').filter({hasText:'Draw a honeybee'}).first().waitFor({state:'hidden'});
  await shot('preview');
  await page.keyboard.press('Control+0');
  await page.waitForFunction(w=>Math.abs(innerWidth-w)<=2,initialWidth);
  await page.waitForFunction(()=>document.querySelector('aside .image img')?.naturalWidth > 0);
  const positions = () => page.evaluate(() => {
    const bounds = sel => document.querySelector(sel).getBoundingClientRect();
    const main = bounds('main'), side = bounds('aside[aria-label="Image"]'), box = bounds('.box');
    return [main.right,side.left,side.width,box.width,box.right];
  });
  const a = await positions();
  assert.ok(Math.abs(a[0]-a[1]) < 1 && a[4] < a[0],JSON.stringify(a));
  const split = page.getByRole('separator',{name:'Resize preview'});
  const edge = await split.boundingBox();
  await page.mouse.move(edge.x+edge.width/2,edge.y+edge.height/2);
  await page.mouse.down();
  await page.mouse.move(edge.x+edge.width/2+99,edge.y+edge.height/2,{steps:10});
  await page.mouse.up();
  const b = await positions();
  assert.ok(Math.abs(b[0]-b[1]) < 1 && b[2] < a[2]-70 && b[3] > a[3]+70 && b[4]<b[0],JSON.stringify([a,b]));
  await split.press('ArrowLeft');
  assert.ok((await positions())[2] > b[2]+10);
  await split.press('Enter');
  await click('Zoom in');
  await page.locator('.paper.zoomed').waitFor();
  await click('Light backdrop');
  await page.locator('.image.light').waitFor();
  await click('Expand preview');
  await aside.locator('button[aria-label="Return to split view"]').waitFor();
  await page.keyboard.press('Escape');
  await split.waitFor();
  await page.keyboard.press('Escape');
  await aside.waitFor({state:'hidden'});
  await page.locator('.md button, .md a').filter({hasText:'your bee'}).first().click();
  await aside.waitFor();
  await click('Close panel');
  replies.push({delta:{images:[{image_url:{url:'data:image/png;base64,' + png.toString('base64')}}]}});
  await send('Show a second version here.');
  await button('Preview generated image').waitFor();
  await button('Preview generated image').click();
  await page.waitForFunction(()=>document.querySelector('aside .image img')?.naturalWidth === 128);
  assert.equal(await aside.getByRole('button',{name:'Save image',exact:true}).count(),1);
  await click('Close panel');
  const before = requests.length;
  replies.push({message:{content:[{type:'text',text:'Here is the alternate.'},{type:'image',b64_json:png.toString('base64')}]}});
  await send('Show one more.');
  await assertText('Here is the alternate.');
  await page.getByRole('button',{name:'Preview generated image',exact:true}).nth(1).waitFor();
  assert.equal(requests.length,before+1);
  console.log('PASS Generated SVG, streamed and non-streamed PNG, file location, in-chat viewing, keyboard, expand and split resizing.');

  await click('New chat');
  const drop = () => invoke('plugin:event|emit',{event:'tauri://drag-drop',payload:{paths:[clip],position:{x:50,y:50}}});
  await drop();
  await click('Remove recording.mp4');
  await page.locator('.att .recording').waitFor({state:'hidden'});
  await fs.copyFile(clip,path.join(project,'recording.mp4'));
  await page.locator('#composer').fill('@recordi');
  await page.locator('.hits').getByText('recording.mp4',{exact:true}).click();
  await page.waitForFunction(()=>document.querySelector('.recording .open:not(:disabled) img')?.naturalWidth,{},{timeout:30000});
  await click('View video recording.mp4');
  await page.waitForFunction(()=>document.querySelector('video')?.readyState >= 2,{},{timeout:30000});
  assert.ok(await page.locator('.frames button').count() >= 2);
  await page.locator('.frames button').nth(1).click();
  await page.waitForFunction(()=>document.querySelector('video')?.currentTime > 3);
  await page.locator('video').evaluate(async v=>{v.muted=true; await v.play();});
  await page.waitForFunction(()=>document.querySelector('video')?.currentTime > 6);
  await page.locator('video').evaluate(v=>v.pause());
  await shot('video');
  // Simulate an unsupported container in the WebView. The temporary MP4
  // should take its place, retain the position and support transcript jumps.
  await page.locator('video').dispatchEvent('error');
  await page.waitForFunction(()=>{
    const v = document.querySelector('video');
    return v?.src.endsWith('/preview') && v.readyState >= 2 && v.currentTime > 5;
  },null,{timeout:30000});
  await click('Transcript');
  assert.match(await page.locator('aside .words').innerText(),/what your country can do for you/i);
  await page.locator('.words .time').first().click();
  await page.waitForFunction(()=>document.querySelector('video')?.currentTime < 3);
  await shot('transcript');
  await click('Frames');
  await page.locator('.frames').waitFor();
  await click('Close panel');
  replies.push('The clip includes a short speech.');
  await send('What is in this clip?');
  await assertText('The clip includes a short speech.');
  const payload = JSON.stringify(requests.at(-1).messages.at(-1));
  assert.ok(payload.includes('data:image/jpeg;base64,'));
  assert.match(payload,/what your country can do for you/i);
  assert.ok(!payload.includes('media.localhost') && !payload.includes('Github') && !payload.includes('windows-suite'));
  await click('View video recording.mp4');
  await page.waitForFunction(()=>document.querySelector('video')?.readyState >= 2);
  await click('Close panel');
  await page.locator('button.chat').filter({hasText:'Draw a honeybee'}).first().click();
  await button('Preview generated image').waitFor();
  await button('Preview bee.svg').waitFor();
  await page.locator('button.chat').filter({hasText:'What is in this clip'}).first().click();
  await button('View video recording.mp4').waitFor();
  console.log('PASS Dropping and cancelling video, @ selection, local transcript and samples, playback, compatibility conversion, seeking, API payload and reload.');
}
try {
  await launch();
  await assertText('Welcome back.');
  assert.ok(!(await page.locator('body').innerText()).includes('PRIVATE OLDER'));
  const detail = await invoke('item',{id:2});
  assert.equal(detail.reasoning,'');
  assert.ok(await invoke('plugin:tray|get_by_id',{id:'harness'}));
  await shot('legacy');
  await click('Settings');
  console.log('Acrylic available', await page.locator('#opacity').isEnabled());
  await click('Connections');
  await page.getByLabel('API key',{exact:true}).fill('fixture-only');
  await click('Save key');
  await assertText('Saved');
  await click('Fetch models');
  await page.getByLabel('Enable private-alt').check();
  await click('Close settings');
  await click('New chat');
  assert.ok((await button('Model').textContent()).includes('Project assistant'));
  await page.locator('.toast > div').waitFor({state:'hidden'});
  await shot('new');
  // The QA build compiles a prerecorded input device in place of Windows audio.
  const message = page.locator('#composer');
  await message.fill('Test transcript');
  await click('Dictate offline in English');
  await button('Stop and insert dictation').waitFor();
  await click('Settings');
  await click('Close settings');
  await button('Dictate offline in English').waitFor();
  assert.equal(await message.inputValue(), 'Test transcript');
  await click('Dictate offline in English');
  await click('Stop and insert dictation');
  await until(async () => /what your country can do for you/i.test(await message.inputValue()), 'offline transcription in the draft', 30000);
  assert.match(await message.inputValue(), /^Test transcript /);
  assert.equal(requests.length, 0);
  console.log('PASS Offline speech through the WebView2 controls, native IPC, packaged engine and editable draft.');
  await message.fill('');
  assert.match(await button('Permissions for this chat').textContent(), /Smart Auto/);
  replies.push(
    call('list_files',{path:other}), call('read_file',{path:path.join(other,'book.txt')}),
    call('write_file',{path:'added.txt',content:'small addition'}), 'Two reads and a project addition completed.'
  );
  await send('Read Library and add a text file.');
  await page.locator('.grant').waitFor();
  await shot('approval');
  await click('Projects');
  const currentProject = page.locator('.project.entry[aria-current="true"]');
  await currentProject.locator('.current').waitFor();
  assert.equal(await currentProject.locator('.title').innerText(),'Northstar');
  assert.equal(await currentProject.getAttribute('title'),project);
  await currentProject.getByText('Needs approval',{exact:true}).waitFor();
  await shot('project-status');
  await page.locator('.project.entry').filter({hasText:'Library'}).click();
  await page.locator('.rail [aria-label="Needs approval"]').waitFor();
  await page.locator('#composer').fill('Draft for Library');
  await click('Close');
  await until(async () => !await visible(), 'active work to hide to tray');
  assert.equal(child.exitCode,null);
  await invoke('show');
  await until(visible,'restore');
  await invoke('plugin:window|close',{label:'main'});
  await until(async () => !await visible(), 'native close while a task is awaiting approval');
  assert.equal(child.exitCode,null);
  await invoke('show');
  await until(visible,'restore after native close');
  await click('Projects');
  assert.equal(await currentProject.locator('.title').innerText(),'Library');
  assert.equal(await currentProject.getAttribute('title'),other);
  await page.locator('.project-row:not(.active) .waiting').first().waitFor();
  await page.locator('.project.entry').filter({hasText:'Northstar'}).click();
  await page.locator('.grant input').check();
  // The approval dialog guards briefly against a click meant for an earlier prompt.
  await delay(500);
  await click('Allow for session');
  await assertText('Two reads and a project addition completed.');
  assert.equal(requests[0].model, exact);
  assert.equal(await fs.readFile(path.join(project,'added.txt'),'utf8'),'small addition');
  assert.ok(requests.some(r => JSON.stringify(r.messages).includes('Chapter one')));
  assert.ok(!(await page.locator('body').innerText()).includes('PRIVATE FIXTURE'));
  assert.deepEqual(await invoke('read_folders',{chat:2}),[other]);
  await shot('smart');
  const before = requests.length;
  await assert.rejects(invoke('send', { chat:2, folder:project, msg:{text:'Stale mode'}, model:exact, effort:'high', mode:'ask' }), /Chat settings changed/);
  assert.equal(requests.length, before);
  await click('Settings'); await click('Permissions'); await click('Revoke');
  await until(async()=>!(await invoke('read_folders',{chat:2})).length,'grant removal');
  await click('Close settings');
  replies.push(call('edit_file',{path:'notes.txt',find:'Original',replace:'Changed'}),'Edit declined.');
  await send('Consider revising notes.');
  await page.locator('.ask').waitFor();
  await click('Reject');
  await page.locator('.ask button[type=submit]').click();
  await assertText('Edit declined.');
  assert.equal(await fs.readFile(path.join(project,'notes.txt'),'utf8'),'Original copy');
  await verifyAIReview();
  await click('New chat');
  await menu('Permissions for this chat','Full Access');
  await click('Enable Full Access');
  await button('Permissions for this chat').getByText('Full Access').waitFor();
  await click('Plan');
  const begin = requests.length;
  replies.push(call('write_file',{path:'unwanted.txt',content:'never created'}),'Read-only plan complete.');
  await send('Make a plan.');
  await assertText('Read-only plan complete.');
  assert.ok(!requests[begin].tools.some(t => ['write_file','edit_file','run_command'].includes(t.function.name)));
  await assert.rejects(fs.access(path.join(project,'unwanted.txt')));
  await shot('plan');
  assert.equal(await button('Plan').getAttribute('aria-pressed'),'true');
  replies.push('Second read-only plan.');
  await send('Revise the plan.');
  await assertText('Second read-only plan.');
  assert.ok(!requests.at(-1).tools.some(t => ['write_file','edit_file','run_command'].includes(t.function.name)));
  assert.equal(await button('Plan').getAttribute('aria-pressed'),'true');
  await menu('Permissions for this chat','Ask');
  replies.push(call('write_file',{path:'planned.txt',content:'approved'}),'Plan implemented.');
  await click('Approve plan');
  await page.locator('.ask').waitFor();
  await assert.rejects(fs.access(path.join(project,'planned.txt')));
  assert.ok(requests.at(-1).tools.some(t => t.function.name === 'write_file'));
  assert.equal(await button('Plan').getAttribute('aria-pressed'),'false');
  await click('Approve');
  await assertText('Plan implemented.');
  assert.equal(await fs.readFile(path.join(project,'planned.txt'),'utf8'),'approved');
  await page.locator('.activity .toggle').last().click();
  await button('Undo task').waitFor();
  // An unrelated edit after the task must survive a cancelled undo.
  await fs.writeFile(path.join(project,'planned.txt'),'newer copy');
  await click('Undo task');
  await assertText('Overwrite newer changes?');
  await click('Cancel');
  assert.equal(await fs.readFile(path.join(project,'planned.txt'),'utf8'),'newer copy');
  await fs.writeFile(path.join(project,'planned.txt'),'approved');
  await click('Undo task');
  await until(async()=>!(await fs.stat(path.join(project,'planned.txt')).catch(()=>null)),'undo new file');
  await assertText('File changes undone');
  replies.push({delta:{content:'No usage data.'},omitUsage:true});
  await send('Continue without a token report.');
  await assertText('No usage data.');
  await page.getByLabel('Context usage unavailable').waitFor();
  const usage = await invoke('usage',{chat:3});
  assert.ok(usage.missing_context && usage.missing_cache && usage.estimated);
  assert.ok(usage.known);
  await page.locator('#composer').fill('Carry this draft.');
  // Paste a synthetic clipboard event. No access to the real clipboard is needed.
  const png = await fs.readFile(path.join(root,'src-tauri','icons','128x128.png'));
  await page.locator('#composer').evaluate((box, bytes) => {
    const data = new DataTransfer();
    data.items.add(new File([Uint8Array.from(bytes)], 'icon.png', {type:'image/png'}));
    box.dispatchEvent(new ClipboardEvent('paste',{bubbles:true, cancelable:true, clipboardData:data}));
  }, [...png]);
  await page.waitForFunction(()=>document.querySelector('.att .thumb img')?.naturalWidth === 128);
  await menu('Model','private-alt');
  await until(async()=>await page.locator('.bubble').count()===0,'new chat');
  assert.equal(await page.locator('#composer').inputValue(),'Carry this draft.');
  await click('View image');
  await page.waitForFunction(()=>document.querySelector('aside .image img')?.naturalWidth === 128);
  await click('Close panel');
  await click('Remove image');
  await button('View image').waitFor({state:'hidden'});
  await click('Settings'); await click('Lady Maria'); await click('Close settings');
  await page.waitForFunction(() => document.querySelector('.art')?.dataset.painted === 'maria');
  await shot('maria');
  const width = await page.evaluate(()=>innerWidth);
  await page.keyboard.press('Control+=');
  await page.waitForFunction(w=>innerWidth<w-35,width);
  assert.equal(await button('Reset zoom').innerText(),'110%');
  await page.keyboard.press('Control+-');
  await page.waitForFunction(w=>Math.abs(innerWidth-w)<=2,width);
  await page.keyboard.press('Control+=');
  await page.waitForFunction(w=>innerWidth<w-35,width);
  await page.locator('#composer').fill('Final draft before native close');
  await invoke('plugin:window|close',{label:'main'}).catch(e => { if (!page.isClosed()) throw e; });
  await until(()=>child.exitCode !== null,'idle close');
  assert.equal(child.exitCode,0);
  await quit();
  await launch(1.25);
  await shot('restart');
  assert.equal(await button('Reset zoom').innerText(),'110%');
  const beforeReset = await page.evaluate(()=>innerWidth);
  await page.keyboard.press('Control+0');
  await page.waitForFunction(w=>innerWidth>w+30,beforeReset);
  await button('Reset zoom').waitFor({state:'hidden'});
  console.log('PASS Native zoom controls, persistence across display scales and reset.');
  assert.equal(await page.locator('#composer').inputValue(),'Final draft before native close');
  assert.ok((await button('Model').textContent()).includes('private-alt'));
  assert.equal(await page.locator('.art').getAttribute('data-painted'),'maria');
  await click('Projects'); await page.locator('.project.entry').filter({hasText:'Library'}).click();
  assert.equal(await page.locator('#composer').inputValue(),'Draft for Library');
  await click('Projects'); await page.locator('.project.entry').filter({hasText:'Northstar'}).click();
  await page.locator('button.chat').filter({hasText:'Read Library'}).first().click();
  await assertText('Edit declined.');
  assert.ok((await button('Permissions for this chat').textContent()).includes('Smart Auto'));
  await click('Settings');
  await click('Connections');
  await page.getByLabel('API key',{exact:true}).fill('fixture-only');
  await click('Save key');
  await assertText('Saved');
  await click('Close settings');
  await click('New chat');
  await menu('Model','Project assistant');
  replies.push({httpError:true});
  await send('Exercise a rejected key.');
  await until(async()=>!!await page.locator('.scroll').getByText(/key|401/i).filter({hasNotText:'Exercise'}).count(), 'visible API key error');
  assert.equal(await page.locator('.readout.cost').innerText(),'Cost —');
  assert.ok(!(await page.locator('body').innerText()).includes('fixture-only'));
  await shot('service-error');
  await verifyMedia(png);
  await menu('Alloy menu','Quit Alloy').catch(e => { if (!page.isClosed()) throw e; });
  await until(()=>child.exitCode !== null,'explicit quit');
  assert.equal(child.exitCode,0);
  assert.equal(replies.length,0);
  assert.equal(apiError,undefined);
  assert.deepEqual(errors,[]);
  console.log('PASS Windows WebView2 legacy load, native IPC, tray, in-flight switches, reads, approval, Plan, undo, pasted image, usage gaps, provider error, storage and restart.');
} catch (e) {
  console.error(apiError ?? e);
  if (page && !page.isClosed()) {
    await shot('failed').catch(()=>{});
    console.log('Last isolated screen', (await page.locator('body').innerText({timeout:1500}).catch(()=>'' )).slice(-600));
  }
  process.exitCode = 1;
} finally {
  await quit();
  api.closeAllConnections();
  api.close();
}
