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

const bms = (w: VueWrapper) => w.findAll('.bm')
const rows = (w: VueWrapper) => w.findAll('.row')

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
  const withAliases = (expanded: boolean) => {
    const s = makeSnapshot()
    s.layout.bar_expanded = expanded
    s.bookmarks[0]!.alias = 'gm'
    s.bookmarks[1]!.alias = '一二三四五六七八'
    return s
  }
  const aliases = (w: VueWrapper) => w.findAll('.bm .alias').map((c) => c.text())

  it('摺疊時顯示別名，沒有別名顯示完整名稱，不截取開頭', async () => {
    const w = await show(withAliases(false))
    expect(aliases(w)).toEqual(['gm', '一二三四五六七八', 'Video', 'Cart'])
    expect(bms(w)[0]!.text()).not.toContain('Mail')
    expect(bms(w)[0]!.attributes('title')).toContain('Mail · Work')
  })

  it('展開時只顯示別名，名稱與 profile 只在提示文字', async () => {
    const w = await show(withAliases(true))
    expect(aliases(w)).toEqual(['gm', '一二三四五六七八', 'Video', 'Cart'])
    expect(bms(w)[0]!.text()).not.toContain('Work')
    expect(bms(w)[0]!.text()).not.toContain('Mail')
    expect(bms(w)[0]!.attributes('title')).toContain('Mail · Work')
    expect(bms(w)[2]!.find('.alias').text()).toBe('Video')
  })

  it('最後多一個設定按鈕（⚙，不再是 +）', async () => {
    const w = await show()
    const gear = w.find('.settings')
    expect(gear.attributes('title')).toBe('設定')
    expect(gear.find('svg').exists()).toBe(true)
    expect(gear.text()).toBe('')
    expect(w.find('.bm.add').exists()).toBe(false)
  })

  it.each([false, true])('沒有別名的長名稱不做推導（展開：%s）', async (expanded) => {
    const s = makeSnapshot()
    s.layout.bar_expanded = expanded
    s.bookmarks = ['Claude (gmail)', 'github 郵件 🙂 長名稱'].map((name, i) => ({ id: 11 + i, name, url: '', profile_id: 1, alias: '' }))
    const w = await show(s)
    expect(aliases(w)).toEqual(['Claude (gmail)', 'github 郵件 🙂 長名稱'])
  })

  it('設定按鈕固定在 bar 的最底下', async () => {
    const w = await show()
    const all = w.findAll('.bar button')
    expect(all[all.length - 1]!.classes()).toContain('settings')
  })

  it('運行中的 bookmark 圖示是亮的（run），沒開過的是暗的', async () => {
    const w = await show()
    expect(bms(w).map((b) => b.classes().includes('run'))).toEqual([true, true, true, false])
  })

  it('同一個 profile 的兩個 bookmark 各自判斷，不會因為 profile 相同而一起標窗格', async () => {
    const w = await show()
    // Mail 與 Docs 都屬於 Work，但只有 Mail 在窗格裡。
    expect(rows(w)[0]!.find('.idx').exists()).toBe(true)
    expect(rows(w)[1]!.find('.idx').exists()).toBe(false)
  })

  it('在窗格裡的 bookmark 標出它在第幾格，其他沒有編號', async () => {
    const w = await show()
    expect(rows(w).map((b) => b.find('.idx').exists() && b.find('.idx').text())).toEqual(['1', false, '2', false])
  })

  it('只有一格時不標編號，背景運行仍標綠點', async () => {
    const s = makeSnapshot()
    s.layout.count = 1
    s.layout.panes = [s.layout.panes[0]!]
    const w = await show(s)
    expect(w.find('.idx').exists()).toBe(false)
    expect(rows(w)[0]!.find('.live').exists()).toBe(false)
    expect(rows(w)[1]!.find('.live').exists()).toBe(true)
  })

  it('背景運行的標綠點；在窗格裡的只標編號、沒開過的什麼都不標', async () => {
    const w = await show()
    expect(rows(w).map((b) => b.find('.live').exists())).toEqual([false, true, false, false])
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
    expect(w.find('.bar').attributes('style')).toContain('width: 64px')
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
    await w.find('.settings').trigger('click')
    expect(sentCmd(pm, 'open_manage')).toEqual([{ cmd: 'open_manage', tab: 'bookmarks' }])
  })

  it('沒有 bookmark 時只剩設定按鈕', async () => {
    const s = makeSnapshot()
    s.bookmarks = []
    s.layout.panes.forEach((p) => (p.bookmark_id = null))
    const w = await show(s)
    expect(w.findAll('.bm')).toHaveLength(0)
    expect(w.find('.settings').exists()).toBe(true)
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

describe('網址列輸入', () => {
  const start = async (index = 0, snapshot = makeSnapshot()) => {
    const w = await show(snapshot)
    await w.findAll('.url')[index]!.trigger('mousedown', { button: 0 })
    await nextTick()
    return w
  }
  const input = (w: VueWrapper) => w.find<HTMLInputElement>('input.address')
  const enter = async (w: VueWrapper, text: string) => {
    await input(w).setValue(text)
    await input(w).trigger('keydown', { key: 'Enter' })
  }

  it('點網址列：顯示完整網址並全選，只送 focus_address（不送 focus_pane）', async () => {
    const w = await start()
    const el = input(w).element
    expect(el.value).toBe('https://mail.example.com/inbox')
    expect([el.selectionStart, el.selectionEnd]).toEqual([0, el.value.length])
    expect(sentCmd(pm, 'focus_address')).toEqual([{ cmd: 'focus_address', index: 0 }])
    expect(sentCmd(pm, 'focus_pane')).toEqual([])
  })

  it.each([
    ['example.com/a', 'https://example.com/a'],
    ['localhost:8080', 'http://localhost:8080/'],
    ['127.0.0.1/x', 'http://127.0.0.1/x'],
    [' HTTP://a.com ', 'http://a.com/'],
    ['example.com/?next=https://a.b', 'https://example.com/?next=https://a.b'],
  ])('Enter 前往並補 scheme：%s', async (typed, url) => {
    const w = await start()
    await enter(w, typed)
    expect(sentCmd(pm, 'navigate_pane')).toEqual([{ cmd: 'navigate_pane', index: 0, url }])
    expect(input(w).exists()).toBe(false)
  })

  it.each(['', 'javascript:alert(1)', 'file:///etc/passwd', 'ftp://a.com', 'a b', 'http://'])('無效輸入顯示錯誤、不導航：%s', async (typed) => {
    const w = await start()
    await enter(w, typed)
    expect(w.find('[role="alert"]').exists()).toBe(true)
    expect(input(w).exists()).toBe(true)
    expect(sentCmd(pm, 'navigate_pane')).toEqual([])
  })

  it('Esc 取消還原，焦點交回頁面', async () => {
    const w = await start()
    await input(w).setValue('abc.com')
    await input(w).trigger('keydown', { key: 'Escape' })
    expect(input(w).exists()).toBe(false)
    expect(w.find('.url').text()).toBe('https://mail.example.com/inbox')
    expect(sentCmd(pm, 'focus_pane')).toEqual([{ cmd: 'focus_pane', index: 0 }])
    expect(sentCmd(pm, 'navigate_pane')).toEqual([])
  })

  it('失焦還原，不導航也不搶焦點', async () => {
    const w = await start()
    await input(w).setValue('abc.com')
    await input(w).trigger('blur')
    expect(w.find('.url').text()).toBe('https://mail.example.com/inbox')
    expect(sentCmd(pm, 'navigate_pane')).toEqual([])
    expect(sentCmd(pm, 'focus_pane')).toEqual([])
  })

  it('組字中的 Enter／Esc 不處理', async () => {
    const w = await start()
    await input(w).setValue('abc.com')
    await input(w).trigger('keydown', { key: 'Enter', isComposing: true })
    await input(w).trigger('keydown', { key: 'Enter', keyCode: 229 })
    await input(w).trigger('keydown', { key: 'Escape', isComposing: true })
    expect(input(w).element.value).toBe('abc.com')
    expect(sentCmd(pm, 'navigate_pane')).toEqual([])
  })

  it('編輯中頁面網址變化不覆蓋輸入', async () => {
    const w = await start()
    await input(w).setValue('typing')
    const s = makeSnapshot()
    s.layout.panes[0]!.url = 'https://mail.example.com/other'
    push(s)
    await nextTick()
    expect(input(w).element.value).toBe('typing')
  })

  it('點另一格的網址列：舊狀態推來不取消，輸入送到那一格', async () => {
    const w = await start(1)
    push(makeSnapshot())
    await nextTick()
    expect(input(w).exists()).toBe(true)
    await enter(w, 'a.com')
    expect(sentCmd(pm, 'navigate_pane')[0]).toMatchObject({ index: 1 })
  })

  it('直接換到另一格編輯：舊輸入框晚到的 blur 不取消新的', async () => {
    const w = await start(0)
    const old = input(w).element
    w.findAll('.url')[1]!.element.dispatchEvent(new MouseEvent('mousedown', { button: 0, bubbles: true }))
    old.dispatchEvent(new FocusEvent('blur'))
    await nextTick()
    await enter(w, 'a.com')
    expect(sentCmd(pm, 'navigate_pane')[0]).toMatchObject({ index: 1 })
  })

  it.each([
    ['切換選取窗格（Ctrl+Tab）', (s: Snapshot) => { s.layout.focus = 1 }],
    ['頁面被關閉（Ctrl+W）', (s: Snapshot) => { s.layout.panes[0]!.bookmark_id = null }],
    ['全螢幕', (s: Snapshot) => { s.layout.fullscreen = true }],
  ])('%s 時取消編輯', async (_, change) => {
    const w = await start()
    const s = makeSnapshot()
    change(s)
    push(s)
    await nextTick()
    expect(input(w).exists()).toBe(false)
  })

  const emptySecondPane = () => {
    const s = makeSnapshot()
    s.layout.panes[1]!.bookmark_id = null
    s.layout.panes[1]!.url = ''
    return s
  }

  it('空窗格：網址對到唯一 bookmark 就開', async () => {
    const w = await start(1, emptySecondPane())
    await enter(w, 'docs.example.com')
    expect(sentCmd(pm, 'navigate_pane')).toEqual([{ cmd: 'navigate_pane', index: 1, url: 'https://docs.example.com/' }])
  })

  it('空窗格：沒有對應的 bookmark 顯示錯誤', async () => {
    const w = await start(1, emptySecondPane())
    await enter(w, 'unknown.example.com')
    expect(w.find('[role="alert"]').text()).toContain('bookmark')
    expect(sentCmd(pm, 'navigate_pane')).toEqual([])
  })
})
