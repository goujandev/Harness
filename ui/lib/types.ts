export interface Provider { id: string; name: string; base: string }
export interface Model { id: string; provider: string; label: string; context: number; price_in: number; price_out: number; price_cached: number; images: boolean; efforts: string[] }
export interface Settings { providers: Provider[]; models: Model[]; model: string; effort: string; vision_model: string | null; search_provider: string; instructions: string; task_limit: number | null; compact_at: number; command_timeout: number; colors: Record<string, number> }
export interface Server { id: string; name: string; folder: string | null; on: boolean; command: string; args: string[]; url: string; env: string[]; headers: string[] }
export interface ServerInfo { id: string; state: 'starting' | 'ready' | 'failed' | 'crashed'; error: string; tools: { name: string; about: string }[]; log: string }
export interface Chat { id: number; folder: string; title: string; updated: number; model: string; effort: string; cost: number; context: number; running: boolean; waiting: boolean }
export interface DiffLine { t: string; a: number | null; b: number | null; s: string }
export interface Diff { path: string; added: number; removed: number; created: boolean; lines: DiffLine[] }
export interface FileChip { name: string; text: string; size?: number }
export interface Message { text: string; images: string[]; files: FileChip[]; plan: boolean }
export type Row = { id: number } & (
  | ({ kind: 'user'; at: number; undone: boolean; steer: boolean } & Message)
  | { kind: 'assistant'; text: string; thought: boolean; reasoning: string | null; think_ms: number; calls: { id: string }[]; stopped: boolean; plan: boolean }
  | { kind: 'tool'; call: string; name: string; args: any; ok: boolean; text: string | null; label: string; images: string[]; diff: Diff | null; ms: number; cost: number }
  | { kind: 'summary'; text: string }
  | { kind: 'notice'; level: string; text: string });
export interface Ask { id: number; call: string; kind: 'edit' | 'command' | 'mcp' | 'search' | 'fetch'; title: string; detail: string; diff: Diff | null; warn: string | null; always: string | null }
export interface Step { text: string; status: string }
export interface Sub { call: string; task: string; line: string; state: string; cost: number }
export interface Live { seq: number; phase: string; line: string; text: string; since: number; think_ms: number; steps: Step[]; subs: Sub[]; asks: Ask[]; queued: string[] }
export interface Proc { id: number; command: string; root: string; chat: number; started: number; state: 'running' | 'exited' | 'stopped' | 'timedout'; code?: number }
export interface GitStatus { repo: boolean; branch: string; files: { path: string; code: string }[] }
export type Panel = { kind: 'changes'; path?: string } | { kind: 'diff'; diff: Diff } | { kind: 'procs'; id?: number } | { kind: 'image'; id: string };
export type AppEvent =
  | { type: 'chat'; chat: Chat } | { type: 'item'; chat: number; item: Row }
  | { type: 'live'; chat: number; seq: number; phase: string; line: string; add: string; reset: boolean; think_ms: number }
  | { type: 'state'; chat: number; live: Live } | { type: 'done'; chat: number; title: string; outcome: string }
  | { type: 'asked'; chat: number } | { type: 'procs' } | { type: 'mcp' };
