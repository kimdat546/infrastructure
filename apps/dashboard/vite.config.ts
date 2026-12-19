import { sveltekit } from '@sveltejs/kit/vite';
import adapter from '@sveltejs/adapter-static';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [sveltekit({
    adapter: adapter(),
    prerender: { entries: ['*'] },
    // Registered by src/lib/pwa.ts so updates wait for an explicit reload prompt.
    serviceWorker: { register: false },
    // Reproducible release builds (scripts/release_build.sh) pin the app version to
    // the source commit; other builds keep Kit's default timestamp.
    ...(process.env.INFRA_BUILD_VERSION ? { version: { name: process.env.INFRA_BUILD_VERSION } } : {}),
    csp: {
      mode: 'hash',
      directives: {
        'default-src': ['self'],
        'script-src': ['self'],
        'style-src': ['self'],
        // Match only the visually hidden style string in Kit 3.5.3's route announcer.
        // A framework change to this attribute must pass the signed browser check.
        'style-src-attr': ['unsafe-hashes', 'sha256-S8qMpvofolR8Mpjy4kQvEm7m1q8clzU4dfDH0AmvZjo='],
        'connect-src': ['self'],
        'img-src': ['self', 'data:'],
        // PWA: same-origin manifest (fetched with Access cookies) and service worker only.
        'manifest-src': ['self'],
        'worker-src': ['self'],
        'object-src': ['none'],
        'base-uri': ['none'],
        'form-action': ['none']
      }
    }
  })],
  server: { host: '127.0.0.1' },
  preview: { host: '127.0.0.1' }
});
