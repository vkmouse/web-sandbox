import { createApp } from 'vue'
import App from './App.vue'
import router from './router'
import './style.css'

// 同一份前端打包出兩個 WebView 的畫面（主介面與彈出層），由 router 的 hash 決定。
const app = createApp(App)

app.use(router)

app.mount('#app')
