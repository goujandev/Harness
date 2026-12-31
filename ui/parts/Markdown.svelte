<script lang="ts">
  import { app } from '../lib/app.svelte';
  import { blocks } from '../lib/markdown';

  let { text, streaming = false }: { text: string; streaming?: boolean } = $props();
  const list = $derived(blocks(text, streaming));

  async function click(e: MouseEvent) {
    if (!(e.target instanceof Element)) return;
    const link = e.target.closest('a');
    const file = e.target.closest<HTMLElement>('[data-file]')?.dataset.file;
    const copy = e.target.closest<HTMLButtonElement>('[data-copy]');
    if (link) {
      e.preventDefault();
      void app.do('open_url', { url: link.getAttribute('href') });
    } else if (file) app.openFile(file);
    else if (copy) {
      const code = copy.closest('.code')?.querySelector('code')?.textContent;
      if (code == null) return;
      try {
        await navigator.clipboard.writeText(code);
        copy.textContent = 'Copied';
        setTimeout(() => copy.textContent = 'Copy', 1500);
      } catch { app.say('Could not copy to the clipboard.', true); }
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (events from native links and buttons in the sanitized Markdown) -->
<div class="md" onclick={click} onauxclick={(e) => (e.target as HTMLElement).closest('a') && e.preventDefault()}>
  {#each list as html, i (i)}<div>{@html html}</div>{/each}
</div>

<style>
  .md {
    display: flow-root; overflow-wrap: anywhere; min-width: 0; line-height: 1.64; font-size: var(--t-body);
    font-weight: 400; tab-size: 4; color: var(--text); user-select: text;
  }
  .md > div + div { margin-top: .82em; }
  .md :global(p), .md :global(ul), .md :global(ol), .md :global(blockquote) { margin: .7em 0; }
  .md :global(h1), .md :global(h2), .md :global(h3), .md :global(h4), .md :global(h5), .md :global(h6) {
    margin: 1em 0 .45em; font-weight: 625; font-size: 1em; line-height: 1.35; letter-spacing: -.012em;
  }
  .md :global(h1) { font-size: 1.28em; }
  .md :global(h2) { font-size: 1.15em; }
  .md :global(strong) { font-weight: 610; }
  .md :global(ul), .md :global(ol) { padding-left: 1.55em; }
  .md :global(li) { margin: .2em 0; }
  .md :global(li::marker) { color: var(--muted); }
  .md :global(li > p) { margin: 0; }
  .md :global(li > ul), .md :global(li > ol) { margin: .28em 0; }
  .md :global(li input) { accent-color: var(--accent); }
  .md :global(a) { color: var(--accent); text-decoration-thickness: 1px; text-underline-offset: 3px; }
  .md :global(blockquote) { padding-left: 13px; border-left: 2px solid var(--line-strong); color: var(--muted); }
  .md :global(hr) { border: 0; border-top: 1px solid var(--line); margin: 1.35em 0; }
  .md :global(table) { display: block; overflow-x: auto; border-collapse: collapse; font-size: .94em; }
  .md :global(th), .md :global(td) { padding: 6px 12px; border-bottom: 1px solid var(--line); text-align: left; min-width: 6em; }
  .md :global(th) { background: #d7edff08; font-weight: 580; }
  .md :global(code), .md :global(button.file) {
    max-width: 100%; padding: 2px 5px; border: 0; border-radius: 5px;
    background: #c8d8ff11; font: 400 .88em/1.5 var(--mono); overflow-wrap: anywhere;
  }
  .md :global(button.file) { cursor: pointer; color: inherit; text-align: left; }
  .md :global(button.file:hover) { color: var(--accent); text-decoration: underline; text-underline-offset: 3px; }
  .md :global(.code) {
    margin: .85em 0; overflow: hidden; border-radius: 12px; border: 1px solid var(--line);
    background: color-mix(in srgb, var(--bg) 67%, transparent);
  }
  .md :global(.code header) {
    display: flex; align-items: center; justify-content: space-between; min-height: 34px; padding: 2px 5px 2px 13px;
    font-size: var(--t-small); color: var(--muted); background: #c8d8ff08;
  }
  .md :global(.code header span) { min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .md :global(.code pre) { margin: 0; padding: 10px 13px 12px; overflow-x: auto; line-height: 1.58; }
  .md :global(.code code) { padding: 0; border: 0; background: none; font-size: .87em; }
  .md > div > :global(:first-child) { margin-top: 0; }
  .md > div > :global(:last-child) { margin-bottom: 0; }
</style>
