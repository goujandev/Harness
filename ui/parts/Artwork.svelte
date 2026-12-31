<script lang="ts">
  import { fade } from 'svelte/transition';
  import { render } from '../lib/artwork';
  import type { Artwork } from '../lib/types';

  let { picture, tint, faded = false, thumbnail = false }: { picture: Artwork; tint: string; faded?: boolean; thumbnail?: boolean } = $props();
  let canvas = $state<HTMLCanvasElement>();
  const duration = () => thumbnail || matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 210;
  $effect(() => {
    if (!canvas || picture === 'none') return;
    const node = canvas, source = picture, colour = tint, small = thumbnail, watermark = faded;
    let stale = false, frame = 0, pending = 0;
    const draw = () => {
      cancelAnimationFrame(frame);
      clearTimeout(pending);
      // During a continuous splitter drag, scale the previous raster instead of
      // rebuilding a high-DPI halftone for every pointer event.
      if (!small && node.dataset.painted === source && node.closest('main')?.parentElement?.querySelector('aside.dragging')) {
        pending = window.setTimeout(draw, 85);
        return;
      }
      frame = requestAnimationFrame(() => {
        void render(node, source, colour, small, watermark, () => stale).catch(() => {
          if (!stale) node.width = 0;
        });
      });
    };
    const observer = new ResizeObserver(draw);
    observer.observe(node, { box: 'device-pixel-content-box' });
    // Changing monitors may alter display scaling without changing the
    // window's CSS dimensions or firing a window resize event.
    let resolution: MediaQueryList;
    const watchScale = () => {
      resolution = matchMedia('(resolution: ' + devicePixelRatio + 'dppx)');
      resolution.addEventListener('change', watchScale, { once: true });
      draw();
    };
    addEventListener('resize', draw);
    watchScale();
    return () => {
      stale = true;
      observer.disconnect();
      resolution.removeEventListener('change', watchScale);
      removeEventListener('resize', draw);
      cancelAnimationFrame(frame);
      clearTimeout(pending);
    };
  });
</script>

{#key picture === 'maria' && !thumbnail ? picture + faded : picture}
  {#if picture !== 'none'}
    <canvas bind:this={canvas} transition:fade={{duration: duration()}} aria-hidden="true" class={['art', picture, { faded, thumbnail }]}></canvas>
  {/if}
{/key}

<style>
  .art {
    pointer-events: none; position: absolute; top: 0; right: 0; width: 100%; height: 100%;
    opacity: 1;
    transition: opacity var(--slow), transform var(--slow) var(--ease);
  }
  .art.maria { opacity: .94; }
  .art.faded { opacity: .082; }
  .art.owl.faded { mask-image: linear-gradient(transparent, black 50px); }
  .art.maria.faded { opacity: .20; mask-image: linear-gradient(90deg, transparent, #0006 48%, black 90%); }
  .art.thumbnail { opacity: 1; }
  @container pane (aspect-ratio < 1 / 1) {
    .art.owl:not(.thumbnail) { height: 90cqw; mask-image: linear-gradient(black 68%, transparent); }
  }
</style>
