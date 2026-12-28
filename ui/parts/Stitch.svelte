<script lang="ts">
  /* A length of webbing with thread running through it. Moves only while something is working. */
  let { width = 34, still = false }: { width?: number; still?: boolean } = $props();
</script>
<span class={['strap', still && 'still']} style:width="{width}px" aria-hidden="true"><i></i></span>
<style>
  .strap { position: relative; display: block; height: 8px; border-radius: 3px; background: var(--accent); overflow: hidden; flex: none; } i { position: absolute; top: 3px; left: -12px; width: 300px; border-top: 2px dashed var(--ink); animation: run .7s linear infinite; }
  .still { background: var(--line-strong); } .still i { animation: none; border-color: var(--bg); } @keyframes run { to { transform: translateX(12px); } }
</style>
