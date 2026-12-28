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
import { Marked, type Token } from 'marked';

for (const [n, l] of Object.entries({ bash, c, cpp, csharp, css, diff, go, ini, java, javascript, json, lua, markdown, powershell, python, rust, sql, typescript, xml, yaml })) hljs.registerLanguage(n, l);
hljs.registerAliases(['toml'], { languageName: 'ini' });
hljs.registerAliases(['svelte', 'vue'], { languageName: 'xml' });
hljs.registerAliases(['luau'], { languageName: 'lua' });
const EXT: Record<string, string> = { rs: 'rust', py: 'python', js: 'javascript', mjs: 'javascript', jsx: 'javascript', ts: 'typescript', tsx: 'typescript', ps1: 'powershell', md: 'markdown', yml: 'yaml', h: 'c', hpp: 'cpp', cs: 'csharp', html: 'xml', sh: 'bash', scss: 'css' };
const FILE = /^(?:[\w@.()\[\]-]+[\\/])*[\w@.()\[\]-]+\.(?:rs|toml|lock|[cm]?[jt]sx?|json|svelte|vue|html?|s?css|md|txt|py|go|java|kt|c|h|cpp|hpp|cs|lua|luau|rb|php|sql|ya?ml|xml|ini|cfg|env|sh|ps1|bat|png|jpe?g|webp|gif|svg|log|csv)(?::\d+(?:[-:]\d+)?)?$/i;
export const esc = (s: string) => s.replace(/[&<>"']/g, (ch) => `&#${ch.charCodeAt(0)};`);

export function highlight(code: string, lang: string): string {
  const l = EXT[lang] ?? lang;
  return hljs.getLanguage(l) && code.length < 60_000 ? hljs.highlight(code, { language: l, ignoreIllegals: true }).value : esc(code);
}
export const langOf = (path: string) => path.split('.').pop()?.toLowerCase() ?? '';

const md = new Marked({
  gfm: true,
  renderer: {
    // Raw HTML from the model is shown as text, never run.
    html: ({ text }) => esc(text),
    image: ({ text, href }) => esc(text || href),
    link({ href, tokens }) {
      const inner = this.parser.parseInline(tokens);
      return /^https?:\/\//i.test(href) ? `<a href="${esc(href)}" title="${esc(href)}">${inner}</a>` : FILE.test(href) ? `<button class="file" data-file="${esc(href)}">${inner}</button>` : inner;
    },
    codespan: ({ text }) => (FILE.test(text) ? `<button class="file" data-file="${esc(text)}">${esc(text)}</button>` : `<code>${esc(text)}</code>`),
    code({ text, lang }) {
      const l = (lang ?? '').split(/[\s:{]/)[0].toLowerCase();
      return `<div class="code"><header><span>${esc(l || 'text')}</span><button class="quiet" data-copy>Copy</button></header><pre><code>${highlight(text, l)}</code></pre></div>`;
    },
  },
});

const cache = new Map<string, string>();
/** One string of HTML per block. Finished blocks are cached, so streaming only redraws the last one. */
export function blocks(text: string, streaming: boolean): string[] {
  const tokens = md.lexer(text);
  const links = tokens.links;
  const list = tokens.filter((t) => t.type !== 'space');
  return list.map((t, i) => {
    const live = streaming && i === list.length - 1;
    const hit = cache.get(t.raw);
    if (hit !== undefined) return hit;
    const html = md.parser(Object.assign([t] as Token[], { links }) as any) as string;
    if (!live) { if (cache.size > 3000) cache.clear(); cache.set(t.raw, html); }
    return html;
  });
}
