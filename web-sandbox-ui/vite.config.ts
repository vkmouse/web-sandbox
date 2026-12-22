import { fileURLToPath, URL } from 'node:url'

import { defineConfig } from 'vitest/config'
import vue from '@vitejs/plugin-vue'

// https://vite.dev/config/
export default defineConfig({
  plugins: [vue()],
  // 重要：build 出來的 index.html 要用「相對路徑」引用 assets（例如
  // `./assets/xxx.js`，不是 `/assets/xxx.js`）。執行環境不是一般的 HTTP
  // server，用絕對路徑會找不到對應的檔案。
  base: './',
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
    },
  },
  build: {
    outDir: 'dist',
  },
  test: {
    // Vue 元件與 window.ipc 都需要 DOM 環境。
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
  },
})
