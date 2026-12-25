import { readFileSync } from 'node:fs'

import vue from '@vitejs/plugin-vue'
import type { Plugin } from 'vite'
import { defineConfig } from 'vitest/config'

// Where compose.yaml serves the application.
const server = process.env.KVITTERT_URL ?? 'http://127.0.0.1:8390'

/** Ships Inter's licence, the SIL OFL 1.1, beside the font, as it asks. */
function fontLicence(): Plugin {
  return {
    name: 'kvittert:font-licence',
    apply: 'build',
    generateBundle() {
      const licence = './node_modules/@fontsource-variable/inter/LICENSE'
      this.emitFile({
        type: 'asset',
        name: 'inter-LICENSE.txt',
        source: readFileSync(new URL(licence, import.meta.url)),
      })
    },
  }
}

export default defineConfig({
  plugins: [vue(), fontLicence()],
  server: {
    port: 5190,
    strictPort: true,
    proxy: { '/api': server, '/auth': server },
  },
  build: { modulePreload: { polyfill: false }, assetsInlineLimit: 0 },
  test: {
    include: ['src/**/*.test.ts'],
  },
})
