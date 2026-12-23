// 測試共用：假的 window.ipc、模擬 Rust 推送狀態、一份標準的畫面狀態。
import { vi, type Mock } from 'vitest'
import '../core/bridge'
import type { Overlay, Snapshot } from '../types'

export type PostMessage = Mock<(message: string) => void>

export function installIpc(): PostMessage {
  const postMessage = vi.fn<(message: string) => void>()
  window.ipc = { postMessage }
  return postMessage
}

/** 前端送出的所有指令（已解析成物件）。 */
export function sent(pm: PostMessage): Array<Record<string, unknown>> {
  return pm.mock.calls.map((c) => JSON.parse(c[0]) as Record<string, unknown>)
}

/** 前端送出的指定指令。 */
export function sentCmd(pm: PostMessage, cmd: string): Array<Record<string, unknown>> {
  return sent(pm).filter((m) => m.cmd === cmd)
}

/** 模擬 Rust 呼叫 `window.__bridgeReceive` 推送狀態。 */
export function push(snapshot: Snapshot) {
  window.__bridgeReceive(JSON.stringify({ type: 'state', data: snapshot }))
}

/**
 * 1100x700 視窗、2 格版面：
 * Mail（id 11，Work）在第 1 格且選取中、Video（id 13，Personal）在第 2 格；Docs 在背景運行、Cart 尚未開啟。
 */
export function makeSnapshot(over: { overlay?: Overlay | null } & Partial<Omit<Snapshot, 'overlay'>> = {}): Snapshot {
  return {
    profiles: [
      { id: 1, name: 'Work' },
      { id: 2, name: 'Personal' },
      { id: 3, name: 'Test' },
      { id: 4, name: 'Shop' },
    ],
    bookmarks: [
      { id: 11, name: 'Mail', url: 'https://mail.example.com', profile_id: 1, alias: '' },
      { id: 12, name: 'Docs', url: 'https://docs.example.com', profile_id: 1, alias: '' },
      { id: 13, name: 'Video', url: 'https://video.example.com', profile_id: 2, alias: '' },
      { id: 14, name: 'Cart', url: 'https://cart.example.com', profile_id: 4, alias: '' },
    ],
    layout: {
      count: 2,
      focus: 0,
      width: 1100,
      height: 700,
      bar_w: 64,
      url_h: 24,
      title_h: 32,
      panes: [
        { index: 0, bookmark_id: 11, x: 48, y: 0, w: 525, h: 700, url: 'https://mail.example.com/inbox' },
        { index: 1, bookmark_id: 13, x: 574, y: 0, w: 526, h: 700, url: '' },
      ],
    },
    loaded: [11, 12, 13],
    overlay: null,
    ...over,
  }
}
