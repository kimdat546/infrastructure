import { sveltekit } from '@sveltejs/kit/vite';
import adapter from '@sveltejs/adapter-static';
import { defineConfig } from 'vite';
export default defineConfig({
  plugins: [sveltekit({ kit: { adapter: adapter(), prerender: { entries: ['*'] } } })],
  server: { host: '127.0.0.1' },
  preview: { host: '127.0.0.1' }
});
