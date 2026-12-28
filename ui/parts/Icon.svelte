<script lang="ts" module>
  const P: Record<string, string> = {
    plus: 'M8 3v10M3 8h10', x: 'M4 4l8 8M12 4l-8 8', chevron: 'M6 4l4 4-4 4', down: 'M4 6l4 4 4-4', check: 'M3.5 8.5l3 3 6-7', send: 'M8 13V3M4 7l4-4 4 4',
    clip: 'M10.5 5.5l-4.2 4.2a1.2 1.2 0 001.7 1.7l4.4-4.4a2.6 2.6 0 00-3.7-3.7L4.2 7.8a4 4 0 005.7 5.7l3.6-3.6', folder: 'M2 12.5v-9h4l1.5 2H14v7z',
    search: 'M7 11.5a4.5 4.5 0 100-9 4.5 4.5 0 000 9zM10.4 10.4L14 14', gear: 'M2 5h7M12 5h2M2 11h2M7 11h7M10.5 3.5v3M5.5 9.5v3', side: 'M2.5 3h11v10h-11zM6 3v10', dots: 'M4 8h.01M8 8h.01M12 8h.01',
    bug: 'M5.5 5.5a2.5 2.5 0 015 0M5 6.5h6v3.5a3 3 0 01-6 0zM5 8.5H2.5M13.5 8.5H11M5.2 11l-2 1.7M10.8 11l2 1.7M5 6.5L3 5M11 6.5L13 5',
    pen: 'M3 13l.7-2.8L10.8 3a1.4 1.4 0 012 2L5.700 12.300z', eye: 'M1.500 8S4 3.500 8 3.500 14.500 8 14.500 8 12 12.500 8 12.500 1.500 8 1.500 8zM8 9.800a1.800 1.800 0 100-3.600 1.800 1.800 0 000 3.600z',
    term: 'M3 4.5L6.5 8 3 11.5M8 12h5', branch: 'M5 10.5v-5M5 5.5a1.5 1.5 0 100-3 1.5 1.5 0 000 3zM5 13.5a1.5 1.5 0 100-3 1.5 1.5 0 000 3zM11 6.5a1.5 1.5 0 100-3 1.5 1.5 0 000 3zM11 6.5c0 2.5-6 1.5-6 4', doc: 'M4 2h5l3 3v9H4zM9 2v3h3',
  };
</script>
<script lang="ts">
  let { name, size = 16 }: { name: string; size?: number } = $props();
</script>
<svg width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width={name === 'dots' ? 2 : 1.4} stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={P[name]} /></svg>
<style>svg { flex: none; }</style>
