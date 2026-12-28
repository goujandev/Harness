<script lang="ts">
  import { app } from '../lib/app.svelte';
  import { blocks } from '../lib/markdown';
  let { text, streaming = false }: { text: string; streaming?: boolean } = $props();
  const list = $derived(blocks(text, streaming));
  function click(e: MouseEvent) {
    const t = e.target as HTMLElement;
    const a = t.closest('a'), file = t.closest<HTMLElement>('[data-file]'), copy = t.closest<HTMLElement>('[data-copy]');
    if (a) { e.preventDefault(); void app.do('open_url', { url: a.getAttribute('href') }); }
    else if (file) app.openFile(file.dataset.file!);
    else if (copy) {
      void navigator.clipboard.writeText(copy.closest('.code')!.querySelector('code')!.textContent ?? '');
      copy.textContent = 'Copied';
      setTimeout(() => (copy.textContent = 'Copy'), 1200);
    }
  }
</script>
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="md" onclick={click} onauxclick={(e) => (e.target as HTMLElement).closest('a') && e.preventDefault()}>
  {#each list as html, i (i)}<div>{@html html}</div>{/each}
</div>
