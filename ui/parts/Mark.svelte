<script lang="ts">
  /* The buckle. Its tongue slides while a task runs and snaps home when it finishes. */
  let { size = 20, busy = false, clicks = 0 }: { size?: number; busy?: boolean; clicks?: number } = $props();
</script>
<svg width={size} height={size} viewBox="0 0 20 20" aria-hidden="true" fill="currentColor">
  <rect x="1" y="1" width="5" height="18" rx="1" /><rect x="14" y="1" width="5" height="18" rx="1" /><path d="M6 6h8v2H6zM6 12h8v2H6z" />
  {#key clicks}<rect class={['tongue', busy && 'busy', clicks > 0 && !busy && 'snap']} x="6" y="9" width="5.5" height="2" rx=".6" />{/key}
</svg>
<style>
  svg { flex: none; overflow: visible; } .busy { animation: slide .9s var(--ease) infinite alternate; } .snap { animation: snap .35s var(--snap); }
  @keyframes slide { from { transform: translateX(-2px); } to { transform: translateX(2.5px); } } @keyframes snap { from { transform: translateX(-4px); } }
</style>
