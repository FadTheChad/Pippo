import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import VueRouter from 'vue-router/vite'
import path from 'path'
import wails from '@wailsio/runtime/plugins/vite'
import vueDevTools from 'vite-plugin-vue-devtools'
import ui from '@nuxt/ui/vite'

// https://vite.dev/config/
export default defineConfig({
  server: {
    host: '127.0.0.1',
    port: Number(process.env.WAILS_VITE_PORT) || 9245,
    strictPort: true,
  },
  plugins: [VueRouter(), vue(), vueDevTools(), ui({ prose: true }), wails('./bindings')],
  resolve: {
    alias: {
      '@': path.resolve(import.meta.dirname, './src'),
      '@bindings': path.resolve(import.meta.dirname, './bindings'),
    },
  },
})
