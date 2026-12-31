<script lang="ts">
  let { color, open = false }: { color: string; open?: boolean } = $props();
  const id = $props.id();
</script>

<svg class:open viewBox="0 0 32 28" aria-hidden="true" focusable="false" style:color>
  <defs>
    <linearGradient id={id} x1="0" x2="0" y1="0" y2="1">
      <stop offset="0" stop-color="currentColor" />
      <stop offset="1" stop-color="color-mix(in srgb, currentColor 74%, #142333)" />
    </linearGradient>
  </defs>
  <path class="back" d="M2 6a3 3 0 0 1 3-3h6.2c1.2 0 1.8.24 2.6.99l1.97 1.83c.56.52 1.16.68 2.08.68H27a3 3 0 0 1 3 3V22a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3Z"/>
  <rect x="4" y="8.5" width="24" height="13" rx="1.5" class="paper"/>
  <g class="cover">
    <path d="M2 12.5A2.5 2.5 0 0 1 4.5 10h23a2.5 2.5 0 0 1 2.5 2.5V22a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3Z" fill={'url(#' + id + ')'}/>
    <path d="M2.6 12.7c0-1.25.88-2.1 2.1-2.1h22.6c1.23 0 2.1.85 2.1 2.1" fill="none" stroke="#ffffff55" stroke-width=".9"/>
  </g>
</svg>

<style>
  svg { display: block; width: var(--folder-size, 22px); height: auto; overflow: visible; filter: drop-shadow(0 1px 1.5px #0003); }
  .back { fill: color-mix(in srgb, currentColor 58%, #0c1622); }
  .paper { fill: color-mix(in srgb, currentColor 26%, #fff); opacity: .8; }
  .cover { transform-origin: 50% 25px; transition: transform 170ms var(--ease); }
  .open .cover { transform: skewX(-6deg) scaleY(.86); }
  :global(.project:hover) .cover { transform: skewX(-8deg) scaleY(.8); }
</style>
