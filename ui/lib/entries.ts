import type { Live, Row } from './types';

type Of<K> = Extract<Row, { kind: K }>;
export type Tool = Of<'tool'>;
export type ToolSummary = Pick<Tool, 'id' | 'name' | 'label' | 'ok' | 'ms' | 'cost'>;
export type Family = 'read' | 'search' | 'edit' | 'command' | 'process' | 'web' | 'agent' | 'checklist' | 'external';
export type ToolGroup = { kind: 'tools'; id: number; family: Family; calls: ToolSummary[] };
export type ActivityItem = ToolGroup | Of<'review'> | { kind: 'update' | 'summary'; id: number; text: string };
export type Work = {
  key: string;
  type: 'activity';
  items: ActivityItem[];
  title: string;
  active: boolean;
  undo?: { task: number; undone: boolean };
};
export type Entry =
  | { key: string; type: 'user'; row: Of<'user'> }
  | { key: string; type: 'text'; id: number; text: string; plan: boolean; last: boolean; paths?: string[]; images?: string[] }
  | { key: string; type: 'gallery'; paths: string[]; images: string[] }
  | Work
  | { key: string; type: 'notice'; row: Of<'notice'>; last: boolean };

const families: Record<string, Family> = {
  read_file: 'read', view_image: 'read', read_result: 'read',
  search_text: 'search', list_files: 'search', edit_file: 'edit', write_file: 'edit',
  run_command: 'command', read_process: 'process', stop_process: 'process',
  web_search: 'web', fetch_page: 'web', investigate: 'agent', update_checklist: 'checklist',
};
export const groupNames: Record<Family, string> = {
  read: 'File reads', search: 'Project searches', edit: 'File edits', command: 'Commands',
  process: 'Processes', web: 'Web research', agent: 'Investigations', checklist: 'Checklist', external: 'Tool calls',
};

/** An elapsed wall-clock interval, never inferred by adding overlapping tool durations. */
export function duration(ms: number): string {
  if (ms < 1000) return 'under a second';
  const seconds = Math.floor(ms / 1000);
  const minutes = Math.floor(seconds / 60);
  if (minutes >= 60) return [Math.floor(minutes / 60) + 'h', minutes % 60 + 'm'].join(' ');
  return minutes ? minutes + 'm ' + seconds % 60 + 's' : seconds + 's';
}

/** Some compatible endpoints wrap private blocks in the content channel.
 * Strip only a leading envelope, including an unfinished streaming envelope.
 * Do not change messages quoting a tag as ordinary text or code. */
const envelopes = ['<think>', '<thinking>', '<reasoning>', '<analysis>'];
export function publicText(input: string, streaming = false): string {
  let text = input;
  while (text.trimStart().startsWith('<')) {
    const start = /^\s*<(think|thinking|reasoning|analysis)>/i.exec(text);
    if (!start) {
      if (streaming && envelopes.some((tag) => tag.startsWith(text.trimStart().toLowerCase()))) return '';
      break;
    }
    const end = new RegExp('</' + start[1] + '>', 'i').exec(text);
    if (!end) return '';
    text = text.slice(end.index + end[0].length).trimStart();
  }
  return text;
}

/** Keep chronology inside a turn. Consecutive related calls share one expandable group.
 * The public projection intentionally does not retain assistant reasoning or arguments. */
export function build(rows: readonly Row[], running: boolean): Entry[] {
  const entries: Entry[] = [];
  let task: Of<'user'> | undefined;
  let items: ActivityItem[] = [];
  let edits = false;
  const paths = new Set<string>(), images = new Set<string>();
  // A generator can finish before the model writes a caption. Keep the work
  // visible even if the user then stops the turn or the last request fails.
  function showPending() {
    if (paths.size && task?.undone) paths.clear();
    if (!paths.size && !images.size) return;
    entries.push({ key:'media-' + (task?.id ?? 0) + '-' + entries.length, type:'gallery', paths:[...paths], images:[...images] });
    paths.clear();
    images.clear();
  }
  function flush(active: boolean, elapsed?: number) {
    if (!items.length) return;
    const title = active ? 'Activity so far' : elapsed && elapsed > 0 ? 'Worked for ' + duration(elapsed) : 'View activity';
    const undo = edits && task && task.can_undo !== false ? { task: task.id, undone: task.undone } : undefined;
    entries.push({ key: 'work-' + items[0].id, type: 'activity', items, title, active, undo });
    items = [];
    edits = false;
  }
  for (const row of rows) {
    const key = 'row-' + row.id;
    switch (row.kind) {
      case 'user':
        if (!row.steer || !task) { flush(false); showPending(); task = row; }
        entries.push({ key, type: 'user', row });
        break;
      case 'assistant': {
        for (const id of row.images ?? []) images.add(id);
        const text = publicText(row.text);
        if (!row.calls.length) {
          flush(false, row.elapsed_ms);
          if (text.trim() || paths.size || images.size) entries.push({
            key, type: 'text', id: row.id, text, plan: row.plan && !row.stopped, last: false,
            ...(paths.size && !task?.undone ? {paths: [...paths]} : {}),
            ...(images.size ? {images: [...images]} : {}),
          });
          paths.clear(); images.clear();
        } else if (text.trim()) {
          items.push({ kind: 'update', id: row.id, text });
        }
        break;
      }
      case 'tool': {
        const family = Object.hasOwn(families, row.name) ? families[row.name] : 'external';
        const prev = items.at(-1);
        const { id, name, label, ok, ms, cost } = row;
        const call = { id, name, label, ok, ms, cost };
        if (prev?.kind === 'tools' && prev.family === family) prev.calls.push(call);
        else items.push({ kind: 'tools', id, family, calls: [call] });
        if (row.ok && row.diff) {
          edits = true;
          if (/\.(svg|png|jpe?g|webp|gif)$/i.test(row.diff.path)) paths.add(row.diff.path);
        }
        if (row.ok && family === 'external') for (const id of row.images ?? []) images.add(id);
        break;
      }
      case 'review':
        items.push(row);
        break;
      case 'summary': {
        const text = publicText(row.text);
        if (text.trim()) items.push({ kind: 'summary', id: row.id, text });
        break;
      }
      case 'notice':
        flush(false);
        if (['error','warn','stopped'].includes(row.level)) showPending();
        entries.push({ key, type: 'notice', row, last: false });
        break;
    }
  }
  flush(running);
  showPending();
  const last = entries.at(-1);
  if (!running && (last?.type === 'text' || last?.type === 'notice')) last.last = true;
  return entries;
}

/** Only a tool action can provide a progress label. In particular, never
 * expose the provider's raw thought line or the full shell command here. */
export function progress(live: Live): string {
  if (live.asks.length) return 'Waiting for approval';
  if (live.phase === 'writing') return 'Writing a reply';
  if (live.phase !== 'tool') return 'Working';
  const line = live.line.trim();
  if (/^Running\b/.test(line)) return 'Running a command';
  if (/^Searching the web\b/.test(line)) return 'Searching the web';
  if (/^Searching\b/.test(line)) return 'Searching the project';
  if (/^Investigating\b/.test(line)) return 'Investigating';
  if (/^Generating an image\b/.test(line)) return 'Generating an image';
  if (/^Opening https?:/i.test(line)) return 'Opening a web page';
  if (/^(Reading|Viewing|Writing|Editing|Listing|Checking|Stopping|Calling|Updating|Summarising|Describing|Waiting)\b/.test(line)) return line;
  return 'Working';
}
