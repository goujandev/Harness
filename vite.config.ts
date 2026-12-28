import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';
export default defineConfig({
  plugins: [svelte({ compilerOptions: { warningFilter: (w) => w.code !== 'class_directive_deprecated' } })],
  clearScreen: false,
  server: { port: 5173, strictPort: true, watch: { ignored: ['**/src-tauri/**', '**/target/**', '**/crates/**'] } },
  build: { target: 'chrome120', modulePreload: false },
});
