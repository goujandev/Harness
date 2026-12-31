import type { Appearance, Brand, Model, Provider } from './types';

export const brands: Record<Brand, string> = {
  deepseek: 'DeepSeek', openai: 'OpenAI', anthropic: 'Anthropic', claude: 'Claude', kimi: 'Kimi', moonshot: 'Moonshot',
  gemini: 'Gemini', google: 'Google', mistral: 'Mistral', qwen: 'Qwen', grok: 'Grok', meta: 'Meta', minimax: 'MiniMax',
  zai: 'Z.ai', ollama: 'Ollama', openrouter: 'OpenRouter', generic: 'Generic',
};

export const remote = (m: Model) => m.remote_id || m.id;
export const keyFor = (id: string) => id === 'near' ? 'near-api-key' : 'provider-' + id;
export const enabled = (m: Model) => m.enabled !== false;
export const priced = (m: Model) => m.priced ?? (m.price_in + m.price_out + m.price_cached > 0);
export const providerLabel = (p?: Provider) => p ? p.name + ' · ' + (p.kind === 'api' ? 'API' : 'Subscription') : 'Connection unavailable';

function detect(s: string): Brand | null {
  if (/deepseek/.test(s)) return 'deepseek';
  if (/kimi/.test(s)) return 'kimi';
  if (/moonshot/.test(s)) return 'moonshot';
  if (/claude/.test(s)) return 'claude';
  if (/anthropic/.test(s)) return 'anthropic';
  if (/(?:^|[^a-z0-9])(?:o[1-9](?=\b)|gpt|chatgpt|codex|openai)/.test(s)) return 'openai';
  if (/gemini/.test(s)) return 'gemini';
  if (/google|gemma/.test(s)) return 'google';
  if (/mistral|codestral|ministral|devstral|mixtral/.test(s)) return 'mistral';
  if (/qwen|alibaba/.test(s)) return 'qwen';
  if (/grok|x\.ai/.test(s)) return 'grok';
  if (/minimax/.test(s)) return 'minimax';
  if (/llama|meta-llama/.test(s) && !/ollama/.test(s)) return 'meta';
  if (/glm-|zhipu|z\.ai/.test(s)) return 'zai';
  if (/ollama/.test(s)) return 'ollama';
  if (/openrouter/.test(s)) return 'openrouter';
  return null;
}

/** Connection names and local display names are deliberately excluded from brand inference. */
export function brand(m?: Model, p?: Provider): Brand {
  if (m?.logo && Object.hasOwn(brands, m.logo)) return m.logo as Brand;
  if (p?.kind === 'codex') return 'openai';
  if (p?.kind === 'claude') return 'claude';
  return (m && detect(remote(m).toLowerCase())) || detect(m?.owner?.toLowerCase() || '') || detect(p?.base?.toLowerCase() || '') || 'generic';
}

export function effortFor(m: Model | undefined, requested?: string) {
  if (!m || m.reasoning === 'none' || !m.efforts.length) return '';
  if (requested && m.efforts.includes(requested)) return requested;
  return ['high', 'medium', 'on'].find(x => m.efforts.includes(x)) ?? m.efforts[0];
}

/** Allocate a stable local key. Never reuse another service's historical model key. */
export function modelKey(p: Provider, id: string, models: Model[]) {
  let key = p.id + ':' + id;
  for (let n = 2; models.some(m => m.id === key); n++) key = p.id + ':' + id + ':' + n;
  return key;
}

export function manualModel(p: Provider, exact: string, models: Model[]): Model {
  const id = exact.trim(), name = id.split('/').pop() || id;
  return {
    id: modelKey(p, id, models), remote_id: id, provider: p.id, label: name, logo: '', owner: '', enabled: true,
    price_in: 0, price_out: 0, price_cached: 0, priced: false, context: 0, images: false, reasoning: 'none', efforts: [],
  };
}

export const palette = ['#52d5a5', '#55aff8', '#95e1e9', '#b198ff', '#f093b0', '#f6bc72', '#d2dde9'];
export const defaultLook: Appearance = {
  artwork: 'owl', owl: palette[0], maria: palette[1], accent: palette[0], independent: false,
  transparency: 12, name: '', avatar: '',
};
export const isHex = (value: string) => /^#[0-9a-f]{6}$/i.test(value);
export function look(input: Appearance | null | undefined) {
  const a = { ...defaultLook, ...input };
  for (const k of ['owl', 'maria', 'accent'] as const) if (!isHex(a[k])) a[k] = defaultLook[k];
  if (!['owl', 'maria', 'none'].includes(a.artwork)) a.artwork = 'owl';
  if (typeof a.name !== 'string') a.name = '';
  if (!/^data:image\/(jpeg|png|webp);base64,/.test(a.avatar)) a.avatar = '';
  a.transparency = Math.max(0, Math.min(60, Number(a.transparency) || 0));
  return a;
}
export function contrast(hex: string) {
  const luminance = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map(x => x <= .04045 ? x / 12.92 : ((x + .055) / 1.055) ** 2.4)
    .reduce((a, x, i) => a + x * [.2126, .7152, .0722][i], 0);
  return luminance;
}
