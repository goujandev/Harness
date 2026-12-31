<script lang="ts">
  import { Box } from '@lucide/svelte';
  import { app } from '../lib/app.svelte';
  import { brand } from '../lib/models';
  import type { Brand, Model, Provider } from '../lib/types';
  import deepseek from '@lobehub/icons-static-svg/icons/deepseek-color.svg';
  import claude from '@lobehub/icons-static-svg/icons/claude-color.svg';
  import kimi from '@lobehub/icons-static-svg/icons/kimi-color.svg';
  import gemini from '@lobehub/icons-static-svg/icons/gemini-color.svg';
  import google from '@lobehub/icons-static-svg/icons/google-color.svg';
  import mistral from '@lobehub/icons-static-svg/icons/mistral-color.svg';
  import qwen from '@lobehub/icons-static-svg/icons/qwen-color.svg';
  import meta from '@lobehub/icons-static-svg/icons/meta-color.svg';
  import minimax from '@lobehub/icons-static-svg/icons/minimax-color.svg';
  import openrouter from '@lobehub/icons-static-svg/icons/openrouter-color.svg';
  import openai from '@lobehub/icons-static-svg/icons/openai.svg';
  import anthropic from '@lobehub/icons-static-svg/icons/anthropic.svg';
  import moonshot from '@lobehub/icons-static-svg/icons/moonshot.svg';
  import grok from '@lobehub/icons-static-svg/icons/grok.svg';
  import zai from '@lobehub/icons-static-svg/icons/zai.svg';
  import ollama from '@lobehub/icons-static-svg/icons/ollama.svg';
  const icons = { deepseek, claude, kimi, gemini, google, mistral, qwen, meta, minimax, openrouter, openai, anthropic, moonshot, grok, zai, ollama };
  const mask = new Set(['openai', 'anthropic', 'moonshot', 'grok', 'zai', 'ollama', 'deepseek', 'kimi']);
  let { model, provider, logo, size = 17 }: { model?: Model; provider?: Provider; logo?: Brand; size?: number } = $props();
  const id = $derived(logo ?? brand(model, provider ?? app.settings?.providers.find(p => p.id === model?.provider)));
</script>
{#if id === 'generic'}<Box {size} />
{:else if mask.has(id)}<span class={['logo', id]} style:width={size + 'px'} style:height={size + 'px'} style:mask-image={'url("' + icons[id] + '")'} aria-hidden="true"></span>
{:else}<img src={icons[id]} width={size} height={size} alt="" draggable="false" />{/if}
<style>
  .logo, img { display: inline-block; flex: none; vertical-align: middle; object-fit: contain; }
  .logo { background: currentColor; mask-position: center; mask-size: contain; mask-repeat: no-repeat; }
  .logo.deepseek { background: #54adf9; }
  .logo.kimi { background: #e3e7ed; }
</style>
