import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [svelte()],
  // With the server's CSP no "data:" files; the phone's WebView is a recent Chromium.
  build: { assetsInlineLimit: 0, target: 'chrome110', modulePreload: { polyfill: false }, rolldownOptions: { input: ['index.html', 'studio.html', 'bar.html', 'ground.html', 'ask.html'] } },
})
