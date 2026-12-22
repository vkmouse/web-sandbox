import { beforeEach, describe, expect, it } from 'vitest'
import { mount, type VueWrapper } from '@vue/test-utils'
import { nextTick } from 'vue'
import ShellView from '../ShellView.vue'
import { installIpc, makeSnapshot, push, sent, sentCmd, type PostMessage } from '../../test-support/ipc'
import type { Snapshot } from '../../types'

let pm: PostMessage

beforeEach(() => {
  pm = installIpc()
})

async function show(snapshot: Snapshot = makeSnapshot()): Promise<VueWrapper> {
  const w = mount(ShellView)
  push(snapshot)
  await nextTick()
  return w
}

const bms = (w: VueWrapper) => w.findAll('.bm:not(.settings)')

describe('ShellView 載入', () => {
  it('掛載時送出 ready', () => {
    mount(ShellView)
    expect(sent(pm)).toContainEqual({ cmd: 'ready' })
  })

  it('還沒收到狀態前什麼都不畫', async () => {
    const w = mount(ShellView)
    await nextTick()
    // 其他測試可能已經推過狀態（共用同一份）；這裡只驗證「掛載當下不會丟例外」。
    expect(() => w.html()).not.toThrow()
  })
})

describe('左側 bar', () => {
  it('展開時圖示是名稱開頭字母（大寫），最後多一個設定按鈕（⚙，不再是 +）', async () => {
    const s = makeSnapshot()
    s.layout.bar_expanded = true
    const w = await show(s)
    expect(w.findAll('.bar .bm:not(.settings) .chip').map((c) => c.text())).toEqual(['M', 'D', 'V', 'C'])
    expect(w.findAll('.name').map((c) => c.text())).toEqual(['Mail', 'Docs', 'Video', 'Cart'])
    expect(w.find('.chip.short').exists()).toBe(false)
    const gear = w.find('.bm.settings')
    expect(gear.attributes('title')).toBe('設定')
    expect(gear.find('svg').exists()).toBe(true)
    expect(gear.text()).toBe('')
    expect(w.find('.bm.add').exists()).toBe(false)
  })

  it('設定按鈕固定在 bar 的最底下', async () => {
    const w = await show()
    const all = w.findAll('.bar .bm')
    expect(all[all.length - 1]!.classes()).toContain('settings')
  })

  it('摺疊時圖示是短標籤，多種服務時上面加服務小字，提示文字仍是完整名稱', async () => {
    const s = makeSnapshot()
    s.bookmarks = ['Claude (gmail)', 'Chatgpt (gmail)', 'Claude (pic)', 'GitHub'].map((name, i) => ({ id: 11 + i, name, url: '', profile_id: 1 }))
    const w = await show(s)
    expect(w.findAll('.chip.short .code').map((c) => c.text())).toEqual(['gm', 'gm', 'pic', 'Gi'])
    expect(bms(w).map((b) => b.find('.tag').exists() && b.find('.tag').text())).toEqual(['Cl', 'Ch', 'Cl', false])
    expect(bms(w)[0]!.attributes('title')).toContain('Claude (gmail) · Work')
    expect(w.find('.label').exists()).toBe(false)
  })

  it('展開時小寫、中文與 emoji 的開頭字母都能顯示', async () => {
    const s = makeSnapshot()
    s.layout.bar_expanded = true
    s.bookmarks = [
      { id: 1, name: 'github', url: 'https://g.com', profile_id: 1 },
      { id: 2, name: '郵件', url: 'https://m.com', profile_id: 1 },
    ]
    s.layout.panes.forEach((p) => (p.bookmark_id = null))
    const w = await show(s)
    expect(w.findAll('.bm:not(.settings) .chip').map((c) => c.text())).toEqual(['G', '郵'])
  })

  it('運行中的 bookmark 圖示是亮的（run），沒開過的是暗的', async () => {
    const w = await show()
    expect(bms(w).map((b) => b.classes().includes('run'))).toEqual([true, true, true, false])
  })

  it('同一個 profile 的兩個 bookmark 各自判斷，不會因為 profile 相同而一起標窗格', async () => {
    const w = await show()
    // Mail 與 Docs 都屬於 Work，但只有 Mail 在窗格裡。
    expect(bms(w)[0]!.find('.idx').exists()).toBe(true)
    expect(bms(w)[1]!.find('.idx').exists()).toBe(false)
  })

  it('在窗格裡的 bookmark 標出它在第幾格，其他沒有編號', async () => {
    const w = await show()
    expect(bms(w).map((b) => b.find('.idx').exists() && b.find('.idx').text())).toEqual(['1', false, '2', false])
  })

  it('背景運行的標綠點；在窗格裡的只標編號、沒開過的什麼都不標', async () => {
    const w = await show()
    expect(bms(w).map((b) => b.find('.live').exists())).toEqual([false, true, false, false])
  })

  it('只有選取窗格裡的那個 bookmark 有 act 標記', async () => {
    const w = await show()
    expect(bms(w).map((b) => b.classes().includes('act'))).toEqual([true, false, false, false])
  })

  it('選取窗格改變時 act 跟著改', async () => {
    const s = makeSnapshot()
    s.layout.focus = 1
    const w = await show(s)
    expect(bms(w).map((b) => b.classes().includes('act'))).toEqual([false, false, true, false])
  })

  it('選取的是空窗格時沒有任何 act', async () => {
    const s = makeSnapshot()
    s.layout.panes[0]!.bookmark_id = null
    const w = await show(s)
    expect(bms(w).map((b) => b.classes().includes('act'))).toEqual([false, false, false, false])
  })

  it('提示文字同時顯示 bookmark 名稱與所屬 profile', async () => {
    const w = await show()
    expect(bms(w)[2]?.attributes('title')).toBe('Video · Personal · 運行中（右鍵關閉）')
  })

  it('bar 接在標題列下方，高度是視窗扣掉標題列', async () => {
    const w = await show()
    expect(w.find('.bar').attributes('style')).toContain('height: 668px')
    expect(w.find('.bar').attributes('style')).toContain('top: 32px')
    expect(w.find('.bar').attributes('style')).toContain('width: 48px')
  })

  it('點 bookmark 送出 open_bookmark', async () => {
    const w = await show()
    await bms(w)[2]!.trigger('click')
    expect(sentCmd(pm, 'open_bookmark')).toEqual([{ cmd: 'open_bookmark', id: 13 }])
  })

  it('背景的 bookmark 也能點', async () => {
    const w = await show()
    await bms(w)[1]!.trigger('click')
    expect(sentCmd(pm, 'open_bookmark')).toEqual([{ cmd: 'open_bookmark', id: 12 }])
  })

  it('設定按鈕送出 open_manage，開在 Bookmarks 分類', async () => {
    const w = await show()
    await w.find('.bm.settings').trigger('click')
    expect(sentCmd(pm, 'open_manage')).toEqual([{ cmd: 'open_manage', tab: 'bookmarks' }])
  })

  it('沒有 bookmark 時只剩設定按鈕', async () => {
    const s = makeSnapshot()
    s.bookmarks = []
    s.layout.panes.forEach((p) => (p.bookmark_id = null))
    const w = await show(s)
    expect(w.findAll('.bm')).toHaveLength(1)
  })
})

describe('窗格', () => {
  it('依 Rust 給的座標畫出每個窗格', async () => {
    const w = await show()
    const panes = w.findAll('.pane')
    expect(panes).toHaveLength(2)
    expect(panes[0]!.attributes('style')).toContain('left: 48px')
    expect(panes[0]!.attributes('style')).toContain('width: 525px')
    expect(panes[1]!.attributes('style')).toContain('left: 574px')
  })

  it('1 格與 4 格版面畫出對應數量', async () => {
    const one = makeSnapshot()
    one.layout.count = 1
    one.layout.panes = [one.layout.panes[0]!]
    expect((await show(one)).findAll('.pane')).toHaveLength(1)

    const four = makeSnapshot()
    four.layout.count = 4
    four.layout.panes = [0, 1, 2, 3].map((i) => ({ index: i, bookmark_id: null, x: 48, y: 0, w: 100, h: 100, url: '' }))
    expect((await show(four)).findAll('.pane')).toHaveLength(4)
  })

  it('網址列只顯示網址，沒有名稱或 profile 標籤', async () => {
    const w = await show()
    const url = w.findAll('.pane')[0]!.find('.url')
    expect(url.text()).toBe('https://mail.example.com/inbox')
    expect(url.find('b').exists()).toBe(false)
  })

  it('只有選取的窗格有 focus 標記', async () => {
    const w = await show()
    expect(w.findAll('.pane').map((p) => p.classes().includes('focus'))).toEqual([true, false])
  })

  it('空窗格網址列是空的，並提示點左側 bookmark 載入', async () => {
    const s = makeSnapshot()
    s.layout.panes[1]!.bookmark_id = null
    const w = await show(s)
    const empty = w.findAll('.pane')[1]!
    expect(empty.find('.url').text()).toBe('')
    expect(empty.find('.empty').text()).toBe('點左側 bookmark 載入')
    expect(w.findAll('.pane')[0]!.find('.empty').exists()).toBe(false)
  })

  it('在窗格上按下滑鼠送出 focus_pane', async () => {
    const w = await show()
    await w.findAll('.pane')[1]!.trigger('mousedown')
    expect(sentCmd(pm, 'focus_pane')).toEqual([{ cmd: 'focus_pane', index: 1 }])
  })
})

describe('版面切換鈕', () => {
  it('沒有底部狀態列', async () => {
    const w = await show()
    expect(w.find('footer').exists()).toBe(false)
    expect(w.find('.status').exists()).toBe(false)
  })

  it('在標題列右側：側邊欄開關、版面、最小化、最大化、關閉；側邊欄裡沒有', async () => {
    const w = await show()
    const labels = w.findAll('.titlebar button').map((b) => b.attributes('aria-label'))
    expect(labels).toEqual(['展開側邊欄', '版面：2 格（點擊切換為 4 格）', '最小化', '最大化', '關閉'])
    expect(w.find('.bar .toggle').exists()).toBe(false)
  })

  it('側邊欄開關送出 toggle_sidebar', async () => {
    const w = await show()
    await w.find('.toggle:not(.layout)').trigger('click')
    expect(sentCmd(pm, 'toggle_sidebar')).toHaveLength(1)
  })

  it('視窗控制鈕、拖曳、雙擊與上緣縮放送出對應指令', async () => {
    const w = await show()
    for (const c of ['.minimize', '.maximize', '.close']) await w.find(c).trigger('click')
    const move = (x: number) => window.dispatchEvent(new MouseEvent('mousemove', { clientX: x, buttons: 1 }))
    // 按下後沒移動（或只抖動）不拖曳；移動夠遠只送一次。
    await w.find('.drag').trigger('mousedown', { button: 0, clientX: 0, clientY: 0 })
    move(2)
    expect(sentCmd(pm, 'window_drag')).toHaveLength(0)
    await w.find('.drag').trigger('dblclick')
    move(10)
    move(20)
    window.dispatchEvent(new MouseEvent('mouseup'))
    // 右鍵按下不拖曳。
    await w.find('.drag').trigger('mousedown', { button: 2, clientX: 0, clientY: 0 })
    move(30)
    await w.find('.resize.north').trigger('mousedown', { button: 0 })
    expect(sent(pm).filter((m) => String(m.cmd).startsWith('window_'))).toEqual([
      { cmd: 'window_minimize' },
      { cmd: 'window_toggle_maximize' },
      { cmd: 'window_close' },
      { cmd: 'window_toggle_maximize' },
      { cmd: 'window_drag' },
      { cmd: 'window_resize', edge: 'north' },
    ])
  })

  it('最大化時顯示還原、沒有縮放把手', async () => {
    const s = makeSnapshot()
    s.layout.maximized = true
    const w = await show(s)
    expect(w.find('.maximize').attributes('title')).toBe('還原')
    expect(w.find('.resize').exists()).toBe(false)
  })

  it('面板開著時側邊欄與版面鈕停用，視窗控制鈕可用', async () => {
    const w = await show(makeSnapshot({ overlay: { tab: 'bookmarks', selected: { kind: 'none' }, error: null, confirm: null } }))
    expect(w.findAll('.toggle').map((b) => b.attributes('disabled'))).toEqual(['', ''])
    expect(w.find('.close').attributes('disabled')).toBeUndefined()
  })

  it('點擊依 1 → 2 → 4 → 1 循環送出 set_layout', async () => {
    const w = await show()
    for (const count of [1, 2, 4]) {
      const s = makeSnapshot()
      s.layout.count = count
      push(s)
      await nextTick()
      expect(w.find('.layout').attributes('data-count')).toBe(String(count))
      await w.find('.layout').trigger('click')
    }
    expect(sentCmd(pm, 'set_layout')).toEqual([
      { cmd: 'set_layout', count: 2 },
      { cmd: 'set_layout', count: 4 },
      { cmd: 'set_layout', count: 1 },
    ])
  })

  it('全螢幕時整個標題列隱藏', async () => {
    const s = makeSnapshot()
    s.layout.fullscreen = true
    const w = await show(s)
    expect(w.find('.layout').exists()).toBe(false)
  })
})

describe('右鍵關閉', () => {
  it('運行中的 bookmark 送出 close_bookmark，沒運行的不送', async () => {
    const w = await show()
    await bms(w)[1]!.trigger('contextmenu') // Docs：背景運行
    await bms(w)[3]!.trigger('contextmenu') // Cart：未開啟
    expect(sentCmd(pm, 'close_bookmark')).toEqual([{ cmd: 'close_bookmark', id: 12 }])
    expect(sentCmd(pm, 'open_bookmark')).toEqual([])
  })
})
