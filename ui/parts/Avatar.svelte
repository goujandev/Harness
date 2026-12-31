<script lang="ts">
  import { UserRound } from '@lucide/svelte';
  import { app } from '../lib/app.svelte';
  let { size = 29 }: { size?: number } = $props();
  const user = $derived(app.appearance);
  const initials = $derived(user.name.trim().split(/\s+/).slice(0, 2).map(n => n[0]).join('').toUpperCase());
</script>
<span class="avatar" style:width={size + 'px'} style:font-size={size * .4 + 'px'} aria-hidden="true">
  {#if user.avatar}<img src={user.avatar} alt="" />{:else if initials}{initials}{:else}<UserRound size={size * .56} />{/if}
</span>
<style>
  .avatar {
    display: inline-grid; place-items: center; aspect-ratio: 1; border-radius: 50%; overflow: hidden;
    background: linear-gradient(142deg, color-mix(in srgb, var(--accent) 45%, #3b4c58), #262735);
    color: #f5fafc; font-weight: 560; line-height: 1; box-shadow: inset 0 0 0 1px #ffffff20;
  }
  img { width: 100%; height: 100%; object-fit: cover; }
</style>
