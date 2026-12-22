// JS ↔ Rust 的訊息收發層：前端只送指令（意圖），Rust 驗證並存檔後把最新狀態推回來。

declare global {
  interface Window {
    ipc: { postMessage(message: string): void }
    __bridgeReceive: (jsonStr: string) => void
  }
}

type Listener = (data: unknown) => void

const listeners: Record<string, Listener> = {}

export const Bridge = {
  send(cmd: string, payload?: Record<string, unknown>) {
    window.ipc.postMessage(JSON.stringify({ cmd, ...(payload ?? {}) }))
  },

  on(type: string, handler: Listener) {
    listeners[type] = handler
  },
}

// Rust 端呼叫的唯一進入點，不要手動呼叫。
window.__bridgeReceive = (jsonStr: string) => {
  let msg: { type: string; data: unknown }
  try {
    msg = JSON.parse(jsonStr)
  } catch (e) {
    console.error('[Bridge] 無法解析 Rust 推送的訊息', e, jsonStr)
    return
  }
  const handler = listeners[msg.type]
  if (handler) handler(msg.data)
}
