import { createApp } from 'vue'
import App from './App.vue'
import router from './router'
import './style.css'

// 沒有引入額外的 request/loading/cache 管理套件：這類邏輯直接寫在對應的
// composable 裡，範例規模用不到額外的依賴。
const app = createApp(App)

app.use(router)

app.mount('#app')
