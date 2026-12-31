import assert from 'node:assert/strict';
import test from 'node:test';
import { build, duration, progress, publicText } from '../ui/lib/entries.ts';
import { blocks, highlight, pictures } from '../ui/lib/markdown.ts';

const user = (id, fields = {}) => ({ id, kind: 'user', text: 'Fix the login bug', plan: false, images: [], files: [], steer: false, undone: false, ...fields });
const reply = (id, fields = {}) => ({
  id, kind: 'assistant', text: 'Fixed.', calls: [], stopped: false, plan: false,
  reasoning: 'Reserved private field', thought: true, think_ms: 10_000, ...fields,
});
const tool = (id, name, fields = {}) => ({
  id, kind: 'tool', name, label: name, ok: true, ms: 1_000, cost: 0, text: 'Reserved raw output',
  args: { path: 'Reserved arguments' }, diff: null, images: [], ...fields,
});
const edit = (id, ok = true) => tool(id, 'edit_file', { ok, diff: { path: 'login.ts', added: 10, removed: 3 } });

test('all work in a turn collapses into one timed disclosure with grouped calls in order', () => {
  const thread = build([
    user(1),
    reply(2, { text: 'Checking session handling.', calls: [{ id: 's1' }, { id: 's2' }] }),
    tool(3, 'list_files'), tool(4, 'search_text'),
    tool(5, 'read_file'), tool(6, 'view_image'), edit(7), tool(8, 'run_command'),
    tool(9, 'search_text'), tool(10, 'mcp__test__lookup'), tool(11, 'update_checklist'),
    reply(12, { elapsed_ms: 154_890 }),
    user(13, { text: 'What was causing it?' }), reply(14, { text: 'An expired session.', elapsed_ms: 3199 }),
  ], false);
  assert.deepEqual(thread.map(e => e.type), ['user', 'activity', 'text', 'user', 'text']);
  assert.equal(thread[1].title, 'Worked for 2m 34s');
  assert.equal(thread[1].active, false);
  assert.deepEqual(thread[1].items.map(item => item.kind === 'tools' ? [item.family, item.calls.map(c => c.id)] : item.text), [
    'Checking session handling.', ['search', [3, 4]], ['read', [5, 6]], ['edit', [7]],
    ['command', [8]], ['search', [9]], ['external', [10]], ['checklist', [11]],
  ]);
  assert.deepEqual(thread[1].undo, { task: 1, undone: false });
  assert.equal(thread[2].last, false);
  assert.equal(thread[4].last, true);
  assert.doesNotMatch(JSON.stringify(thread), /Reserved|think_ms|thought|reasoning|added|removed/);
});

test('AI Review stays in chronological activity with costs and preserves undo', () => {
  const review = { id: 3, kind: 'review', call: 'e1', action: 'Edit login.ts', model: 'Reviewer', effort: 'low', decision: 'approve',
    reason: 'Requested change.', at: 1000, ms: 310, usage: { prompt: 80, cached: 0, completion: 12 }, cost: 0.00012 };
  const entries = build([user(1), reply(2, { text: '', calls: [{ id: 'e1' }] }), review, edit(4), reply(5)], false);
  assert.deepEqual(entries.map(e => e.type), ['user', 'activity', 'text']);
  assert.deepEqual(entries[1].items.map(i => i.kind), ['review', 'tools']);
  assert.deepEqual(entries[1].items[0], review);
  assert.deepEqual(entries[1].undo, { task: 1, undone: false });
  assert.doesNotMatch(JSON.stringify(entries), /Reserved/);
});

test('steering keeps undo tied to the originating task and never revives missing snapshots', () => {
  for (const [fields, expected] of [
    [{ can_undo: true }, { task: 11, undone: false }],
    [{ undone: true, can_undo: true }, { task: 11, undone: true }],
    [{ can_undo: false }, undefined],
  ]) {
    const thread = build([user(11, fields), edit(12), user(13, { steer: true }), edit(14), reply(15)], false);
    assert.deepEqual(thread.map(e => e.type), ['user', 'user', 'activity', 'text']);
    assert.deepEqual(thread[2].undo, expected);
    assert.equal(thread[2].title, 'View activity');
  }
  assert.equal(build([user(1), edit(2, false), reply(3)], false)[1].undo, undefined);
});

test('only current complete plans can be approved, with stopped or failed turns remaining recoverable', () => {
  const rows = [user(1, { plan: true }), reply(2, { plan: true })];
  assert.equal(build(rows, false).at(-1).last, true);
  assert.equal(build(rows, true).at(-1).last, false);
  assert.equal(build([user(3), reply(4, { plan: true, stopped: true })], false).at(-1).plan, false);
  const retry = build([...rows, user(3), tool(4, 'run_command'), { kind: 'notice', id: 5, level: 'error', text: 'Operation failed.' }], false);
  assert.equal(retry[1].last, false);
  assert.equal(retry[3].title, 'View activity');
  assert.equal(retry[4].type, 'notice');
  assert.equal(retry[4].last, true);
});

test('a running task exposes current public progress only and never invents elapsed time', () => {
  const rows = [user(1), reply(2, { calls: [{ id: 'test' }], text: '<think>Reserved</think>Opening files.' }), tool(3, 'read_file')];
  const work = build(rows, true).at(-1);
  assert.equal(work.active, true);
  assert.equal(work.items[0].text, 'Opening files.');
  assert.equal(work.title, 'Activity so far');
  assert.equal(build([...rows, reply(4)], false).at(-2).title, 'View activity');
  assert.equal(duration(134), 'under a second');
  assert.equal(duration(10_600), '10s');
  assert.equal(duration(80_200), '1m 20s');
  assert.equal(duration(3_677_000), '1h 1m');
});

test('partial private envelopes stay invisible across token boundaries while ordinary code survives', () => {
  const preface = ' <think>Reserved prose here</think>\n<analysis>More reserved text</analysis>';
  for (let i = 0; i <= preface.length; i++) {
    assert.equal(publicText(preface.slice(0, i), true).trim(), '');
  }
  assert.equal(publicText(preface + '\nVisible answer'), 'Visible answer');
  assert.equal(publicText('<THINKING>private'), '');
  assert.equal(publicText('Use <think> as a literal in your code.'), 'Use <think> as a literal in your code.');
  assert.equal(publicText('<div>Escaped HTML</div>', true), '<div>Escaped HTML</div>');
});

test('live status never includes commands, search queries or raw thought lines', () => {
  const state = { asks: [], phase: 'tool' };
  assert.equal(progress({ ...state, line: 'Reading ui/login.ts' }), 'Reading ui/login.ts');
  assert.equal(progress({ ...state, line: 'Running command with secret' }), 'Running a command');
  assert.equal(progress({ ...state, line: 'Searching the web for secret' }), 'Searching the web');
  assert.equal(progress({ ...state, line: 'Searching for secret' }), 'Searching the project');
  assert.equal(progress({ ...state, phase: 'thinking', line: 'Reading private reasoning' }), 'Working');
  assert.equal(progress({ ...state, asks: [{}] }), 'Waiting for approval');
});

test('Markdown keeps reference targets local to the current answer', () => {
  const render = path => blocks('[docs][ref]\n\n[ref]: https://example.invalid/' + path, false).join('');
  assert.match(render('one'), /example\.invalid\/one/);
  assert.match(render('two'), /example\.invalid\/two/);
  assert.doesNotMatch(blocks('[docs][ref]', false).join(''), /href=/);
});

test('Markdown renders remote images and raw HTML inertly and handles arbitrary code labels', () => {
  const html = blocks('<img src=x onerror=alert(1)>\n\n![secret](https://example.invalid/test.png)\n\n[go](javascript:alert(1))', false).join('');
  assert.doesNotMatch(html, /<img|<script|href=|example\.invalid/);
  assert.match(html, /secret/);
  assert.equal(highlight('<script>', 'constructor'), '&#60;script&#62;');
  assert.match(blocks('[login](ui/login.ts)\n\n[docs](https://example.invalid)', true).join(''), /data-file="ui\/login.ts"/);
  assert.match(blocks('[docs](https://example.invalid)', false).join(''), /href="https:\/\/example.invalid"/);
});

test('project image outputs include local Markdown and Windows paths exactly once', () => {
  const folder = 'C:\\Work Space';
  const text = [
    '[Open your bee](bee.svg)', '![art](./bee.svg)', '`assets/cover image.png`',
    'C:\\Work Space\\shot 2.JPG', 'Saved icon.webp.', '[again](/C:/Work%20Space/shot%202.JPG)',
  ].join('\n\n');
  assert.deepEqual(pictures(text, folder, ['bee.svg']), ['bee.svg', 'assets/cover image.png', 'shot 2.JPG', 'icon.webp']);
  const rejected = [
    '[fake.jpg](https://example.invalid/a.png)', '![tag](https://example.invalid/external.gif)',
    '[outside](../../private.png)', '[outside](C:/outside/dont.png)', '[outside](file://server/path.svg)',
    '[link](//server/share/test.jpg)', '<img src="local.png">', '```md\nexample.gif\n```',
  ].join('\n\n');
  assert.deepEqual(pictures(rejected, folder), []);
});

test('generated pictures stay with their turn and keep user input and raw tool data private', () => {
  const thread = build([user(1), tool(2,'view_image',{images:['input']}), tool(3,'write_file',{diff:{path:'new.png'}}),
    tool(4,'mcp__draw',{images:['out1','out2']}), reply(5), user(6), reply(7)], false);
  assert.deepEqual(thread[2].images,['out1','out2']);
  assert.deepEqual(thread[2].paths,['new.png']);
  assert.equal(thread[4].images,undefined);
  assert.equal(thread[4].paths,undefined);
  assert.doesNotMatch(JSON.stringify(thread),/Reserved raw output|Reserved arguments/);
});

test('completed pictures stay visible while the caption is pending and after a stop or failure', () => {
  const rows = [user(1), tool(2,'generate_image',{images:['finished']})];
  assert.deepEqual(build(rows,true).at(-1).images,['finished']);
  const error = {kind:'notice',level:'error',text:'Session ended',id:3};
  const stopped = build([...rows,error],false);
  assert.deepEqual(stopped.at(-2).images,['finished']);
  assert.equal(stopped.at(-1).last,true);
  const done = build([...rows,reply(3)],false);
  assert.equal(done.filter(e=>e.images).length,1);
  assert.deepEqual(done.at(-1).images,['finished']);
});
