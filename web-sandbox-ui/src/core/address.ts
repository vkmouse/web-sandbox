// 網址列的網址檢查，規則與 Rust 的 `service/automation/address.rs` 相同（Rust 會再驗一次）。
// 只准 http、https；沒寫協定時補上（localhost、127.0.0.1、[::1] 用 http，其他用 https）。

export type Address = { url: string } | { error: string }

export function toUrl(raw: string): Address {
  const s = raw.trim()
  if (!s) return { error: '請輸入網址' }
  const lower = s.toLowerCase()
  let full = s
  if (!/^https?:\/\//.test(lower)) {
    if (/^[a-z][a-z0-9+.-]*:\/\//.test(lower) || /^(javascript|data|file|about|mailto|blob):/.test(lower)) {
      return { error: '只能開 http 或 https 網址' }
    }
    const host = lower.split(/[/:?#]/)[0]
    const local = host === 'localhost' || host === '127.0.0.1' || lower.startsWith('[::1]')
    full = `${local ? 'http' : 'https'}://${s}`
  }
  try {
    const url = new URL(full)
    if (url.hostname) return { url: url.href }
  } catch {
    // 落到下面的錯誤
  }
  return { error: '網址格式不對' }
}
