import { secs } from './app.svelte';
import type { Row } from './types';

type Of<K> = Extract<Row, { kind: K }>;
export type Bit = { type: 'thought'; id: number; ms: number } | { type: 'tool'; row: Of<'tool'> };
export interface FileSum { path: string; added: number; removed: number; created: boolean }
export type Entry =
  | { key: string; type: 'user'; row: Of<'user'> } | { key: string; type: 'text'; row: Of<'assistant'>; last: boolean }
  | { key: string; type: 'activity'; bits: Bit[]; title: string; failed: number } | { key: string; type: 'notice'; row: Of<'notice'> }
  | { key: string; type: 'summary'; row: Of<'summary'> } | { key: string; type: 'changes'; task: number; files: FileSum[]; undone: boolean };

/** Turn stored rows into what is drawn: consecutive thoughts and tool calls become one line. */
export function build(rows: Row[], running: boolean): Entry[] {
  const out: Entry[] = [];
  let bits: Bit[] = [];
  let task: Of<'user'> | null = null;
  let files = new Map<string, FileSum>();
  let lastText: Extract<Entry, { type: 'text' }> | null = null;
  const flush = () => {
    if (bits.length) out.push({ key: `a${bits[0].type === 'tool' ? bits[0].row.id : bits[0].id}`, type: 'activity', bits, title: title(bits), failed: bits.filter((b) => b.type === 'tool' && !b.row.ok).length });
    bits = [];
  };
  const close = () => {
    flush();
    if (task && files.size) out.push({ key: `t${task.id}`, type: 'changes', task: task.id, files: [...files.values()], undone: task.undone });
    files = new Map();
  };
  for (const r of rows) {
    if (r.kind === 'user') {
      if (r.steer) flush(); else { close(); task = r; }
      out.push({ key: `r${r.id}`, type: 'user', row: r });
    } else if (r.kind === 'assistant') {
      if (r.thought) bits.push({ type: 'thought', id: r.id, ms: r.think_ms });
      if (r.text.trim()) { flush(); lastText = { key: `r${r.id}`, type: 'text', row: r, last: false }; out.push(lastText); }
    } else if (r.kind === 'tool') {
      if (r.name === 'update_checklist') continue;
      bits.push({ type: 'tool', row: r });
      if (r.diff && r.ok) {
        const f = files.get(r.diff.path) ?? { path: r.diff.path, added: 0, removed: 0, created: r.diff.created };
        files.set(r.diff.path, { ...f, added: f.added + r.diff.added, removed: f.removed + r.diff.removed });
      }
    } else { flush(); out.push({ key: `r${r.id}`, type: r.kind, row: r } as Entry); }
  }
  if (running) flush(); else { close(); if (lastText) lastText.last = true; }
  return out;
}

const GROUPS: [string[], (n: number) => string][] = [
  [['read_file', 'view_image'], (n) => `Read ${n} files`], [['search_text', 'list_files'], (n) => `Searched ${n} times`],
  [['edit_file', 'write_file'], (n) => `Made ${n} edits`], [['run_command'], (n) => `Ran ${n} commands`],
  [['read_process', 'stop_process'], (n) => `Checked processes ${n} times`], [['web_search', 'fetch_page'], (n) => `Looked up ${n} pages`], [['investigate'], (n) => `Investigated ${n} questions`],
];
export function title(bits: Bit[]): string {
  const parts: string[] = [];
  const ms = bits.reduce((t, b) => t + (b.type === 'thought' ? b.ms : 0), 0);
  if (bits.some((b) => b.type === 'thought')) parts.push(`Thought for ${secs(ms)}`);
  const tools = bits.flatMap((b) => (b.type === 'tool' ? [b.row] : []));
  const seen = new Set<Row>();
  for (const t of tools) {
    if (seen.has(t)) continue;
    const g = GROUPS.find(([names]) => names.includes(t.name));
    const same = tools.filter((x) => (g ? g[0].includes(x.name) : x.name === t.name));
    same.forEach((x) => seen.add(x));
    parts.push(same.length === 1 || !g ? (same.length === 1 ? t.label : `${t.label} and ${same.length - 1} more`) : g[1](same.length));
  }
  return parts.map((p, i) => (i ? p[0].toLowerCase() + p.slice(1) : p)).join(', ');
}
