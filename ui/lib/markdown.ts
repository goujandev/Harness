import hljs from 'highlight.js/lib/core';
import bash from 'highlight.js/lib/languages/bash';
import c from 'highlight.js/lib/languages/c';
import cpp from 'highlight.js/lib/languages/cpp';
import csharp from 'highlight.js/lib/languages/csharp';
import css from 'highlight.js/lib/languages/css';
import diff from 'highlight.js/lib/languages/diff';
import go from 'highlight.js/lib/languages/go';
import ini from 'highlight.js/lib/languages/ini';
import java from 'highlight.js/lib/languages/java';
import javascript from 'highlight.js/lib/languages/javascript';
import json from 'highlight.js/lib/languages/json';
import lua from 'highlight.js/lib/languages/lua';
import markdown from 'highlight.js/lib/languages/markdown';
import powershell from 'highlight.js/lib/languages/powershell';
import python from 'highlight.js/lib/languages/python';
import rust from 'highlight.js/lib/languages/rust';
import sql from 'highlight.js/lib/languages/sql';
import typescript from 'highlight.js/lib/languages/typescript';
import xml from 'highlight.js/lib/languages/xml';
import yaml from 'highlight.js/lib/languages/yaml';
import { Marked } from 'marked';
import { picturePath } from './media.ts';

for (const [n, l] of Object.entries({ bash, c, cpp, csharp, css, diff, go, ini, java, javascript, json, lua, markdown, powershell, python, rust, sql, typescript, xml, yaml })) hljs.registerLanguage(n, l);
hljs.registerAliases(['toml'], { languageName: 'ini' });
hljs.registerAliases(['svelte', 'vue'], { languageName: 'xml' });
hljs.registerAliases(['luau'], { languageName: 'lua' });
const EXT: Record<string, string> = { rs: 'rust', py: 'python', js: 'javascript', mjs: 'javascript', jsx: 'javascript', ts: 'typescript', tsx: 'typescript', ps1: 'powershell', md: 'markdown', yml: 'yaml', h: 'c', hpp: 'cpp', cs: 'csharp', html: 'xml', sh: 'bash', scss: 'css' };
const FILE = /^(?:[\w@.()\[\]-]+[\\/])*[\w@.()\[\]-]+\.(?:rs|toml|lock|[cm]?[jt]sx?|json|svelte|vue|html?|s?css|md|txt|py|go|java|kt|c|h|cpp|hpp|cs|lua|luau|rb|php|sql|ya?ml|xml|ini|cfg|env|sh|ps1|bat|png|jpe?g|webp|gif|svg|log|csv)(?::\d+(?:[-:]\d+)?)?$/i;
export const esc = (s: string) => s.replace(/[&<>"']/g, (ch) => `&#${ch.charCodeAt(0)};`);

export function highlight(code: string, lang: string): string {
  const l = Object.hasOwn(EXT, lang) ? EXT[lang] : lang;
  return hljs.getLanguage(l) && code.length < 60_000 ? hljs.highlight(code, { language: l, ignoreIllegals: true }).value : esc(code);
}
export const langOf = (path: string) => path.split('.').pop()?.toLowerCase() ?? '';

const md = new Marked({
  gfm: true,
  renderer: {
    // Raw HTML from the model is shown as text, never run.
    html: ({ text }) => esc(text),
    image: ({ text, href }) => {
      const path = picturePath(href);
      return path ? '<button class="file" data-file="' + esc(path) + '">' + esc(text || path) + '</button>' : esc(text || href);
    },
    link({ href, tokens }) {
      const inner = this.parser.parseInline(tokens);
      const picture = picturePath(href);
      if (picture) return '<button class="file" data-file="' + esc(picture) + '">' + inner + '</button>';
      return /^https?:\/\//i.test(href) ? `<a href="${esc(href)}" title="${esc(href)}">${inner}</a>` : FILE.test(href) ? `<button class="file" data-file="${esc(href)}">${inner}</button>` : inner;
    },
    codespan({ text }) {
      const path = picturePath(text);
      return path || FILE.test(text) ? '<button class="file" data-file="' + esc(path || text) + '">' + esc(text) + '</button>' : '<code>' + esc(text) + '</code>';
    },
    code({ text, lang }) {
      const l = (lang ?? '').split(/[\s:{]/)[0].toLowerCase();
      return `<div class="code"><header><span>${esc(l || 'text')}</span><button class="quiet" data-copy>Copy</button></header><pre><code>${highlight(text, l)}</code></pre></div>`;
    },
  },
});

const cache = new Map<string, string>();
let cachedChars = 0;
/** One string of HTML per block. Finished blocks are cached, so streaming only redraws the last one. */
export function blocks(text: string, streaming: boolean): string[] {
  const tokens = md.lexer(text);
  // The same reference label can point to different URLs in different replies.
  const independent = !Object.keys(tokens.links).length;
  const list = tokens.filter((t) => t.type !== 'space');
  return list.map((t, i) => {
    const live = streaming && i === list.length - 1;
    const hit = independent ? cache.get(t.raw) : undefined;
    if (hit !== undefined) return hit;
    const html = md.parser([t]);
    if (independent && !live && html.length < 120_000) {
      if (cache.size >= 3000 || cachedChars >= 2_000_000) {
        cache.clear();
        cachedChars = 0;
      }
      cache.set(t.raw, html);
      cachedChars += t.raw.length + html.length;
    }
    return html;
  }).filter(Boolean);
}

// Only ordinary local references become previews. Never fetch a remote image,
// mistake a code example for an output, or inspect a link's display text.
export function pictures(text: string, folder: string, changed: string[] = []) {
  const paths = new Map<string, string>();
  const root = folder.replaceAll('\\', '/').replace(/\/+$/, '') + '/';
  function add(raw: string) {
    const path = picturePath(raw);
    if (!path || paths.size >= 8) return;
    if (/^[a-z]:\//i.test(path) && !path.toLowerCase().startsWith(root.toLowerCase())) return;
    const relative = path.toLowerCase().startsWith(root.toLowerCase()) ? path.slice(root.length) : path;
    paths.set(relative.toLowerCase(), relative);
  }
  changed.forEach(add);
  if (/\.(?:svg|png|jpe?g|gif|webp)\b/i.test(text)) {
    const skip = new Set<object>();
    md.walkTokens(md.lexer(text), t => {
      if (skip.has(t)) {
        if ('tokens' in t) t.tokens?.forEach(token => skip.add(token));
      } else if (t.type === 'image' || t.type === 'link') {
        add(t.href);
        t.tokens?.forEach(token => skip.add(token));
      } else if (t.type === 'codespan') add(t.text);
      else if (t.type === 'text') {
        for (const match of t.text.matchAll(/(?:^|[\s("'“])((?:[a-z]:[\\/][^<>"|\r\n]*?|(?:\.?[\\/])?[\p{L}\d_@.()\\/-]+)\.(?:png|jpe?g|webp|gif|svg))(?=$|[\s)"'”.,;!?])/giu)) add(match[1]);
      }
    });
  }
  return [...paths.values()];
}
