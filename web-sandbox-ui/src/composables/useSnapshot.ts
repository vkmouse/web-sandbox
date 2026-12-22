import { ref } from 'vue'
import { Bridge } from '../core/bridge'
import type { Snapshot } from '../types'

const snap = ref<Snapshot | null>(null)

/**
 * 主介面與彈出層是兩個獨立的 WebView（各自一份 JS），都訂閱同一份 Rust 狀態。
 * 先註冊 handler 再送 ready，Rust 收到 ready 才推第一份狀態，避免推得比頁面載入還早而遺失。
 */
export function useSnapshot() {
  Bridge.on('state', (data) => {
    snap.value = data as Snapshot
  })
  Bridge.send('ready')
  return { snap }
}
