import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest'
import { Bridge } from '../bridge'

let postMessage: Mock<(message: string) => void>

beforeEach(() => {
  postMessage = vi.fn<(message: string) => void>()
  window.ipc = { postMessage }
})

afterEach(() => {
  vi.restoreAllMocks()
})

describe('Bridge.send', () => {
  it('把指令序列化成 JSON 送給 window.ipc', () => {
    Bridge.send('now')
    expect(postMessage).toHaveBeenCalledTimes(1)
    expect(JSON.parse(postMessage.mock.calls[0]![0])).toEqual({ cmd: 'now' })
  })

  it('payload 會和 cmd 合併成同一層', () => {
    Bridge.send('save', { name: 'a', n: 2 })
    expect(JSON.parse(postMessage.mock.calls[0]![0])).toEqual({ cmd: 'save', name: 'a', n: 2 })
  })

  it('payload 不能蓋掉 cmd 之前的順序語意（cmd 在前，payload 同名欄位會覆蓋）', () => {
    // 記錄目前行為：{ cmd, ...payload }，payload 裡若有 cmd 會覆蓋。
    Bridge.send('a', { cmd: 'b' })
    expect(JSON.parse(postMessage.mock.calls[0]![0]).cmd).toBe('b')
  })
})

describe('window.__bridgeReceive', () => {
  it('依 type 分派給對應 handler 並帶入 data', () => {
    const handler = vi.fn()
    Bridge.on('t-dispatch', handler)
    window.__bridgeReceive(JSON.stringify({ type: 't-dispatch', data: { now: 'x' } }))
    expect(handler).toHaveBeenCalledWith({ now: 'x' })
  })

  it('沒有註冊的 type 會被忽略，不會丟例外', () => {
    expect(() =>
      window.__bridgeReceive(JSON.stringify({ type: 'nobody-listens', data: 1 })),
    ).not.toThrow()
  })

  it('不是合法 JSON 時記錄錯誤並忽略', () => {
    const err = vi.spyOn(console, 'error').mockImplementation(() => {})
    const handler = vi.fn()
    Bridge.on('t-invalid', handler)
    expect(() => window.__bridgeReceive('not json')).not.toThrow()
    expect(err).toHaveBeenCalledTimes(1)
    expect(handler).not.toHaveBeenCalled()
  })

  it('同一個 type 重複註冊時，後註冊的取代前一個', () => {
    const first = vi.fn()
    const second = vi.fn()
    Bridge.on('t-replace', first)
    Bridge.on('t-replace', second)
    window.__bridgeReceive(JSON.stringify({ type: 't-replace', data: 1 }))
    expect(first).not.toHaveBeenCalled()
    expect(second).toHaveBeenCalledWith(1)
  })

  it('能正確收下含引號、換行與中文的資料', () => {
    const handler = vi.fn()
    Bridge.on('t-text', handler)
    const text = 'say "hi"\n換行 🙂'
    window.__bridgeReceive(JSON.stringify({ type: 't-text', data: { text } }))
    expect(handler).toHaveBeenCalledWith({ text })
  })
})
