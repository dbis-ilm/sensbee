import { readFileSync } from 'node:fs'
import { fileURLToPath, URL } from 'node:url'

import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'

const pkg = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf-8')) as {
  version: string
}

export default defineConfig({
  plugins: [vue()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
    },
  },
  define: {
    // Shown in the sidebar / login footer
    __APP_VERSION__: JSON.stringify(pkg.version),
  },
  server: {
    port: 5173,
    // A different port would break port forwarding and the HMR websocket, so fail instead
    strictPort: true,
    // Set by the dev container, undefined (= localhost) otherwise
    host: process.env.VITE_DEV_HOST,
    watch: {
      // Needed when the sources are bind-mounted from a Windows drive (no inotify events)
      usePolling: process.env.VITE_USE_POLLING === 'true',
      interval: 200,
    },
  },
})