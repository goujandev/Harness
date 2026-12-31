export type ApprovalMode = 'ask' | 'edits' | 'smart' | 'ai_review' | 'full';
export type Brand = 'deepseek' | 'openai' | 'anthropic' | 'claude' | 'kimi' | 'moonshot' | 'gemini' | 'google' | 'mistral' | 'qwen' | 'grok' | 'meta' | 'minimax' | 'zai' | 'ollama' | 'openrouter' | 'generic';
export interface Provider { kind: 'api' | 'claude' | 'codex'; id: string; name: string; base: string }
export interface Model { id: string; provider: string; remote_id: string; owner: string; logo: string; enabled: boolean; priced: boolean | null; reasoning: 'effort' | 'thinking' | 'none'; label: string; context: number; price_in: number; price_out: number; price_cached: number; images: boolean; efforts: string[] }
export interface Limit { label: string; remaining_percent: number; resets_at: number | null; measured_at?: number | null }
export interface Usage {
  prompt: number; cached: number; completion: number; context_window: number; providers?: string[];
  known: boolean; estimated: boolean; missing_context: boolean; missing_cache: boolean; missing_price: boolean; limits: Limit[];
}
export interface Discovery { models: Model[]; status: string; limits: Limit[] }
export type Artwork = 'owl' | 'maria' | 'none';
export interface Appearance { artwork: Artwork; owl: string; maria: string; accent: string; independent: boolean; transparency: number; avatar: string; name: string }
export interface Settings { ask_by_default?: boolean; review_by_default?: boolean; reviewer_model?: string | null; reviewer_effort?: string; appearance: Appearance | null; providers: Provider[]; models: Model[]; model: string; effort: string; vision_model: string | null; search_provider: string; instructions: string; task_limit: number | null; compact_at: number; command_timeout: number; colors: Record<string, number> }
export interface Server { id: string; name: string; folder: string | null; on: boolean; command: string; args: string[]; url: string; env: string[]; headers: string[] }
export interface ServerInfo { id: string; state: 'starting' | 'ready' | 'failed' | 'crashed'; error: string; tools: { name: string; about: string }[]; log: string }
export interface Chat { id: number; folder: string; title: string; updated: number; model: string; effort: string; cost: number; context: number; running: boolean; waiting: boolean }
export interface DiffLine { t: string; a: number | null; b: number | null; s: string }
export interface Diff { path: string; added: number; removed: number; created: boolean; lines: DiffLine[] }
export interface FileChip { name: string; text: string; size?: number }
export interface Video {
  id: string; name: string; duration: number; frames: {id: string; seconds: number}[]; transcript: string;
}
export interface Message { videos?: Video[]; text: string; images: string[]; files: FileChip[]; plan: boolean }
export type Row = { id: number } & (
  | ({ kind: 'user'; can_undo?: boolean; at: number; undone: boolean; steer: boolean } & Message)
  | { kind: 'assistant'; images?: string[]; elapsed_ms?: number; text: string; thought: boolean; reasoning: string | null; think_ms: number; calls: { id: string }[]; stopped: boolean; plan: boolean }
  | { kind: 'tool'; call: string; name: string; args: any; ok: boolean; text: string | null; label: string; images: string[]; diff: Diff | null; ms: number; cost: number }
  | { kind: 'review'; call: string; action: string; model: string; effort: string; decision: 'approve' | 'deny' | 'ask'; reason: string; at: number; ms: number; usage: Pick<Usage, 'prompt' | 'cached' | 'completion'> | null; cost: number | null }
  | { kind: 'summary'; text: string }
  | { kind: 'notice'; level: string; text: string });
export interface Ask { id: number; call: string; kind: 'edit' | 'command' | 'mcp' | 'search' | 'fetch' | 'read'; title: string; detail: string; diff: Diff | null; warn: string | null; always: string | null; read_folder: string | null }
export interface Step { text: string; status: string }
export interface Sub { call: string; task: string; line: string; state: string; cost: number }
export interface Live { seq: number; phase: string; line: string; text: string; since: number; think_ms: number; steps: Step[]; subs: Sub[]; asks: Ask[]; queued: string[] }
export interface Proc { id: number; command: string; root: string; chat: number; started: number; state: 'running' | 'exited' | 'stopped' | 'timedout'; code?: number }
export interface GitStatus { repo: boolean; branch: string; files: { path: string; code: string }[] }
export type Media = { kind: 'image'; id: string; path?: never } | { kind: 'image'; path: string; id?: never } | { kind: 'video'; clip: Video };
export type Panel = Media | { kind: 'changes'; path?: string } | { kind: 'diff'; diff: Diff } | { kind: 'procs'; id?: number };
export type AppEvent =
  | { type: 'chat'; chat: Chat } | { type: 'item'; chat: number; item: Row }
  | { type: 'live'; chat: number; seq: number; phase: string; line: string; add: string; reset: boolean; think_ms: number }
  | { type: 'state'; chat: number; live: Live } | { type: 'done'; chat: number; title: string; outcome: string }
  | { type: 'asked'; chat: number } | { type: 'procs' } | { type: 'mcp' };
