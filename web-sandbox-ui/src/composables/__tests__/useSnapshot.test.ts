import { beforeEach, describe, expect, it, vi } from 'vitest'
import { installIpc, makeSnapshot, push, sent, type PostMessage } from '../../test-support/ipc'

let pm: PostMessage

beforeEach(() => {
  vi.resetModules()
  pm = installIpc()
})

async function load() {
  const { useSnapshot } = await import('../useSnapshot')
  return useSnapshot()
}

describe('useSnapshot', () => {
  it('一開始沒有狀態，要等 Rust 推送', async () => {
    const { snap } = await load()
    expect(snap.value).toBeNull()
  })

  it('載入後送出 ready，讓 Rust 知道可以推第一份狀態', async () => {
    await load()
    expect(sent(pm)).toEqual([{ cmd: 'ready' }])
  })

  it('先註冊接收 handler 才送 ready（避免 Rust 推得比頁面準備好還早）', async () => {
    let handlerReadyWhenSent = false
    pm.mockImplementation(() => {
      // ready 送出的當下，推送一份狀態，必須收得到。
      push(makeSnapshot())
      handlerReadyWhenSent = true
    })
    const { snap } = await load()
    expect(handlerReadyWhenSent).toBe(true)
    expect(snap.value?.profiles).toHaveLength(4)
  })

  it('每次收到 state 就整份換掉', async () => {
    const { snap } = await load()
    push(makeSnapshot())
    expect(snap.value?.layout.count).toBe(2)
    const next = makeSnapshot()
    next.layout.count = 4
    push(next)
    expect(snap.value?.layout.count).toBe(4)
  })

  it('不是 state 類型的訊息不會影響狀態', async () => {
    const { snap } = await load()
    push(makeSnapshot())
    window.__bridgeReceive(JSON.stringify({ type: 'other', data: { nope: true } }))
    expect(snap.value?.profiles).toHaveLength(4)
  })

  it('多個元件共用同一份狀態', async () => {
    const a = await load()
    const { useSnapshot } = await import('../useSnapshot')
    const b = useSnapshot()
    push(makeSnapshot())
    expect(a.snap.value).toBe(b.snap.value)
  })
})
