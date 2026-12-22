import { createRouter, createWebHashHistory } from 'vue-router'
import ShellView from '../views/ShellView.vue'
import OverlayView from '../views/OverlayView.vue'

// 同一份前端打包出兩個 WebView 的畫面：`#/` 是主介面，`#/overlay` 是彈出層。
// 用 hash history：沒有真正的 HTTP server 處理路由 fallback。
const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'shell', component: ShellView },
    { path: '/overlay', name: 'overlay', component: OverlayView },
  ],
})

export default router
