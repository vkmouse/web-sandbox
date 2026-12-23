import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { mount, type VueWrapper } from '@vue/test-utils'
import { nextTick } from 'vue'
import OverlayView from '../OverlayView.vue'
import { installIpc, makeSnapshot, push, sentCmd, type PostMessage } from '../../test-support/ipc'
import type { Overlay, Snapshot } from '../../types'

let pm: PostMessage
// 元件掛載時會在 window 上聽 Esc；每個測試結束都要卸載，否則監聽器會越積越多。
const mounted: VueWrapper[] = []

beforeEach(() => {
  pm = installIpc()
})

afterEach(() => {
  mounted.splice(0).forEach((w) => w.unmount())
})

async function show(overlay: Overlay | null, tweak?: (s: Snapshot) => void): Promise<VueWrapper> {
  const w = mount(OverlayView)
  mounted.push(w)
  const s = makeSnapshot({ overlay })
  tweak?.(s)
  push(s)
  await nextTick()
  return w
}

/** Rust 推來一份新狀態（面板已經開著）。 */
async function repush(overlay: Overlay | null, tweak?: (s: Snapshot) => void) {
  const s = makeSnapshot({ overlay })
  tweak?.(s)
  push(s)
  await nextTick()
}

/** Bookmarks 分類，預設看 Mail（id 11，Work）。 */
const bm = (over: Partial<Overlay> = {}): Overlay => ({ tab: 'bookmarks', selected: { kind: 'item', id: 11 }, error: null, confirm: null, ...over })
/** Profiles 分類，預設看 Work（id 1，底下有 Mail 與 Docs）。 */
const pf = (over: Partial<Overlay> = {}): Overlay => ({ tab: 'profiles', selected: { kind: 'item', id: 1 }, error: null, confirm: null, ...over })
const draft = (tab: 'bookmarks' | 'profiles', profile_id: number | null = 1, over: Partial<Overlay> = {}): Overlay => ({
  tab,
  selected: { kind: 'new', profile_id },
  error: null,
  confirm: null,
  ...over,
})

const rows = (w: VueWrapper) => w.findAll('.items .row')
const names = (w: VueWrapper) => rows(w).map((r) => r.find('.name').text())
const val = (w: VueWrapper, sel: string) => (w.find(sel).element as HTMLInputElement).value
const isDisabled = (w: VueWrapper, sel: string) => (w.find(sel).element as HTMLButtonElement).disabled

describe('沒有彈出層', () => {
  it('什麼都不畫', async () => {
    const w = await show(null)
    expect(w.find('.backdrop').exists()).toBe(false)
  })
})

describe('面板外觀', () => {
  it('標題是「設定」，有關閉鈕', async () => {
    const w = await show(bm())
    expect(w.find('.dialog').attributes('role')).toBe('dialog')
    expect(w.find('.titlebar .title').text()).toBe('設定')
    await w.find('.titlebar .x').trigger('click')
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(1)
  })

  it('左側分類顯示數量，目前的有 on 標記', async () => {
    const w = await show(bm())
    const cats = w.findAll('.cats button')
    expect(cats.map((c) => c.find('span').text())).toEqual(['Bookmarks', 'Profiles'])
    expect(cats.map((c) => c.find('.count').text())).toEqual(['4', '4'])
    expect(cats.map((c) => c.classes().includes('on'))).toEqual([true, false])
  })

  it('切換分類送出 open_manage', async () => {
    const w = await show(bm())
    await w.findAll('.cats button')[1]!.trigger('click')
    expect(sentCmd(pm, 'open_manage')).toEqual([{ cmd: 'open_manage', tab: 'profiles' }])
  })

  it('依 Rust 給的分類顯示對應的新增鈕文字', async () => {
    expect((await show(bm())).find('button.new').text()).toBe('新增 Bookmark')
    expect((await show(pf())).find('button.new').text()).toBe('新增 Profile')
  })
})

describe('Bookmarks 清單', () => {
  it('列出每個 bookmark，副標是所屬 profile 與網址，選到的有 sel 標記', async () => {
    const w = await show(bm({ selected: { kind: 'item', id: 13 } }))
    expect(names(w)).toEqual(['Mail', 'Docs', 'Video', 'Cart'])
    expect(rows(w)[2]!.find('.sub').text()).toBe('Personal · https://video.example.com')
    expect(rows(w).map((r) => r.classes().includes('sel'))).toEqual([false, false, true, false])
  })

  it('點一列送出 open_edit_bookmark', async () => {
    const w = await show(bm())
    await rows(w)[1]!.trigger('click')
    expect(sentCmd(pm, 'open_edit_bookmark')).toEqual([{ cmd: 'open_edit_bookmark', id: 12 }])
  })

  it('新增送出 open_add_bookmark', async () => {
    const w = await show(bm())
    await w.find('button.new').trigger('click')
    expect(sentCmd(pm, 'open_add_bookmark')).toHaveLength(1)
  })

  it('垃圾桶只送出詢問（ask_delete_bookmark），不會直接刪，也不會順便選取', async () => {
    const w = await show(bm())
    await rows(w)[3]!.find('.trash').trigger('click')
    expect(sentCmd(pm, 'ask_delete_bookmark')).toEqual([{ cmd: 'ask_delete_bookmark', id: 14 }])
    expect(sentCmd(pm, 'confirm')).toEqual([])
    expect(sentCmd(pm, 'open_edit_bookmark')).toEqual([])
  })

  it('搜尋可以比對名稱、網址與所屬 profile，只影響顯示、不送任何指令', async () => {
    const w = await show(bm())
    const search = w.find('.search')
    await search.setValue('video')
    expect(names(w)).toEqual(['Video'])
    await search.setValue('cart.example')
    expect(names(w)).toEqual(['Cart'])
    await search.setValue('WORK')
    expect(names(w)).toEqual(['Mail', 'Docs'])
    await search.setValue('沒有這個')
    expect(rows(w)).toHaveLength(0)
    expect(w.find('.none').text()).toBe('沒有符合的項目')
    expect(sentCmd(pm, 'open_edit_bookmark')).toEqual([])
  })

  it('換分類時搜尋字會清掉', async () => {
    const w = await show(bm())
    await w.find('.search').setValue('video')
    await repush(pf())
    expect(val(w, '.search')).toBe('')
    expect(names(w)).toEqual(['Work', 'Personal', 'Test', 'Shop'])
  })

  it('沒有 bookmark 時清單顯示提示，右側是空狀態，但仍能新增', async () => {
    const w = await show(bm({ selected: { kind: 'none' } }), (s) => (s.bookmarks = []))
    expect(w.find('.none').text()).toBe('還沒有 bookmark')
    expect(w.find('.empty').text()).toContain('還沒有 bookmark')
    expect(w.find('.f-name').exists()).toBe(false)
    expect(w.find('button.new').exists()).toBe(true)
  })
})

describe('Bookmark 詳細資料', () => {
  it('帶入選到的 bookmark，並能選 profile', async () => {
    const w = await show(bm({ selected: { kind: 'item', id: 13 } }))
    expect(w.find('h1').text()).toBe('Video')
    expect(w.find('.tag').text()).toBe('Personal')
    expect(val(w, '.f-name')).toBe('Video')
    expect(val(w, '.f-url')).toBe('https://video.example.com')
    expect(val(w, '.f-profile')).toBe('2')
    expect(w.findAll('.f-profile option').map((o) => o.text())).toEqual(['請選擇', 'Work', 'Personal', 'Test', 'Shop'])
  })

  it('沒有修改時「儲存」與「還原」都不能按，也沒有未儲存的標記', async () => {
    const w = await show(bm())
    expect(isDisabled(w, 'button.save')).toBe(true)
    expect(isDisabled(w, 'button.revert')).toBe(true)
    expect(w.find('.dot').exists()).toBe(false)
  })

  it('改了就能儲存，清單那一列出現未儲存的標記，儲存送出 save_bookmark 帶目前輸入的值', async () => {
    const w = await show(bm())
    await w.find('.f-name').setValue('Inbox')
    await w.find('.f-url').setValue('https://inbox.example.com')
    await w.find('.f-profile').setValue('2')
    expect(isDisabled(w, 'button.save')).toBe(false)
    expect(rows(w)[0]!.find('.dot').exists()).toBe(true)
    await w.find('button.save').trigger('click')
    expect(sentCmd(pm, 'save_bookmark')).toEqual([
      { cmd: 'save_bookmark', id: 11, name: 'Inbox', url: 'https://inbox.example.com', profile_id: 2, alias: '' },
    ])
  })

  it('前後多的空白不算修改', async () => {
    const w = await show(bm())
    await w.find('.f-name').setValue('  Mail ')
    expect(isDisabled(w, 'button.save')).toBe(true)
  })

  it('還原把輸入改回已存的內容', async () => {
    const w = await show(bm())
    await w.find('.f-name').setValue('Inbox')
    await w.find('button.revert').trigger('click')
    expect(val(w, '.f-name')).toBe('Mail')
    expect(isDisabled(w, 'button.save')).toBe(true)
  })

  it('Enter 在有修改時儲存，沒修改時不送', async () => {
    const w = await show(bm())
    await w.find('.f-name').trigger('keydown.enter')
    expect(sentCmd(pm, 'save_bookmark')).toEqual([])
    await w.find('.f-name').setValue('Inbox')
    await w.find('.f-name').trigger('keydown.enter')
    expect(sentCmd(pm, 'save_bookmark')).toHaveLength(1)
  })

  it('驗證失敗：顯示錯誤，輸入的值仍保留', async () => {
    const w = await show(bm())
    await w.find('.f-url').setValue('oops')
    await repush(bm({ error: '網址格式不正確' }))
    expect(w.find('.err').text()).toBe('網址格式不正確')
    expect(val(w, '.f-url')).toBe('oops')
    expect(isDisabled(w, 'button.save')).toBe(false)
  })

  it('儲存成功：推回來的資料變了，輸入框跟著更新，不再是未儲存', async () => {
    const w = await show(bm())
    await w.find('.f-name').setValue('  Inbox ')
    await repush(bm(), (s) => (s.bookmarks[0]!.name = 'Inbox'))
    expect(val(w, '.f-name')).toBe('Inbox')
    expect(w.find('h1').text()).toBe('Inbox')
    expect(isDisabled(w, 'button.save')).toBe(true)
  })

  it('換選另一個 bookmark：輸入改成那一個的內容，沒存的修改不會帶過去', async () => {
    const w = await show(bm())
    await w.find('.f-name').setValue('Inbox')
    await repush(bm({ selected: { kind: 'item', id: 12 } }))
    expect(val(w, '.f-name')).toBe('Docs')
    expect(w.find('.dot').exists()).toBe(false)
  })

  it('關掉再重開同一項：沒存的修改不會留著', async () => {
    const w = await show(bm())
    await w.find('.f-name').setValue('Inbox')
    await repush(null)
    await repush(bm())
    expect(val(w, '.f-name')).toBe('Mail')
  })

  it('刪除鈕送出 ask_delete_bookmark（只問，不刪）', async () => {
    const w = await show(bm())
    await w.find('button.remove').trigger('click')
    expect(sentCmd(pm, 'ask_delete_bookmark')).toEqual([{ cmd: 'ask_delete_bookmark', id: 11 }])
    expect(sentCmd(pm, 'confirm')).toEqual([])
  })
})

describe('新增 bookmark（草稿）', () => {
  it('右側是空白表單，profile 帶 Rust 給的預設，只有「取消」與「建立」', async () => {
    const w = await show(draft('bookmarks', 2))
    expect(w.find('h1').text()).toBe('新增 Bookmark')
    expect(val(w, '.f-name')).toBe('')
    expect(val(w, '.f-url')).toBe('')
    expect(val(w, '.f-profile')).toBe('2')
    expect(w.find('button.create').exists()).toBe(true)
    expect(w.find('button.cancel').exists()).toBe(true)
    expect(w.find('button.save').exists()).toBe(false)
    expect(w.find('button.remove').exists()).toBe(false)
  })

  it('清單最上面多一列草稿（有未儲存標記），標題隨輸入的名稱變動', async () => {
    const w = await show(draft('bookmarks'))
    expect(rows(w)).toHaveLength(5)
    expect(rows(w)[0]!.classes()).toEqual(expect.arrayContaining(['draft', 'sel']))
    expect(rows(w)[0]!.find('.name').text()).toBe('未命名的 bookmark')
    expect(rows(w)[0]!.find('.dot').exists()).toBe(true)
    await w.find('.f-name').setValue('News')
    expect(rows(w)[0]!.find('.name').text()).toBe('News')
  })

  it('建立送出 save_bookmark（id 是 null），帶目前輸入的值', async () => {
    const w = await show(draft('bookmarks', 3))
    await w.find('.f-name').setValue('News')
    await w.find('.f-url').setValue('https://news.example.com')
    await w.find('button.create').trigger('click')
    expect(sentCmd(pm, 'save_bookmark')).toEqual([
      { cmd: 'save_bookmark', id: null, name: 'News', url: 'https://news.example.com', profile_id: 3, alias: '' },
    ])
  })

  it('Enter 也能建立', async () => {
    const w = await show(draft('bookmarks'))
    await w.find('.f-name').setValue('News')
    await w.find('.f-url').trigger('keydown.enter')
    expect(sentCmd(pm, 'save_bookmark')).toHaveLength(1)
  })

  it('取消送出 open_manage（回到這個分類的預設選取）', async () => {
    const w = await show(draft('bookmarks'))
    await w.find('button.cancel').trigger('click')
    expect(sentCmd(pm, 'open_manage')).toEqual([{ cmd: 'open_manage', tab: 'bookmarks' }])
  })

  it('驗證失敗：草稿仍在，錯誤顯示，輸入的值保留', async () => {
    const w = await show(draft('bookmarks'))
    await w.find('.f-name').setValue('News')
    await w.find('.f-url').setValue('oops')
    await repush(draft('bookmarks', 1, { error: '網址格式不正確' }))
    expect(w.find('.err').text()).toBe('網址格式不正確')
    expect(val(w, '.f-name')).toBe('News')
    expect(val(w, '.f-url')).toBe('oops')
    expect(w.find('h1').text()).toBe('新增 Bookmark')
  })

  it('建立成功：Rust 改選新的那一項，表單換成它的內容', async () => {
    const w = await show(draft('bookmarks'))
    await w.find('.f-name').setValue('News')
    await w.find('.f-url').setValue('https://news.example.com')
    await repush(bm({ selected: { kind: 'item', id: 20 } }), (s) =>
      s.bookmarks.push({ id: 20, name: 'News', url: 'https://news.example.com', profile_id: 1, alias: '' }),
    )
    expect(w.find('h1').text()).toBe('News')
    expect(w.find('button.save').exists()).toBe(true)
    expect(rows(w).filter((r) => r.classes().includes('draft'))).toHaveLength(0)
    expect(isDisabled(w, 'button.save')).toBe(true)
  })
})

describe('Bookmark 別名', () => {
  const withAlias = (s: Snapshot) => (s.bookmarks[0]!.alias = 'gm')

  it('帶入已存的別名；只改別名也能儲存', async () => {
    const w = await show(bm(), withAlias)
    expect(val(w, '.f-alias')).toBe('gm')
    expect(isDisabled(w, 'button.save')).toBe(true)
    await w.find('.f-alias').setValue('mail')
    await w.find('button.save').trigger('click')
    expect(sentCmd(pm, 'save_bookmark')).toEqual([
      { cmd: 'save_bookmark', id: 11, name: 'Mail', url: 'https://mail.example.com', profile_id: 1, alias: 'mail' },
    ])
  })

  it('超過 8 字：顯示錯誤、不能儲存，Enter 也不送', async () => {
    const w = await show(bm())
    await w.find('.f-alias').setValue('123456789')
    expect(w.find('.alias-err').exists()).toBe(true)
    expect(isDisabled(w, 'button.save')).toBe(true)
    await w.find('.f-alias').trigger('keydown', { key: 'Enter' })
    expect(sentCmd(pm, 'save_bookmark')).toEqual([])
  })

  it('以字元數計算：8 個 emoji 可以', async () => {
    const w = await show(bm())
    await w.find('.f-alias').setValue('🙂'.repeat(8))
    expect(w.find('.alias-err').exists()).toBe(false)
    expect(isDisabled(w, 'button.save')).toBe(false)
  })

  it('新增時可填別名；打名稱不會自動帶出別名', async () => {
    const w = await show(draft('bookmarks', 3))
    await w.find('.f-name').setValue('Claude (gmail)')
    expect(val(w, '.f-alias')).toBe('')
    await w.find('.f-url').setValue('https://news.example.com')
    await w.find('.f-alias').setValue('gm')
    await w.find('button.create').trigger('click')
    expect(sentCmd(pm, 'save_bookmark')[0]!.alias).toBe('gm')
  })
})

describe('Profiles', () => {
  it('列出每個 profile 與它底下的 bookmark 數', async () => {
    const w = await show(pf())
    expect(names(w)).toEqual(['Work', 'Personal', 'Test', 'Shop'])
    expect(rows(w).map((r) => r.find('.sub').text())).toEqual(['2 個 bookmark', '1 個 bookmark', '0 個 bookmark', '1 個 bookmark'])
  })

  it('點一列送出 open_edit_profile，新增送出 open_add_profile，垃圾桶送出 ask_delete_profile', async () => {
    const w = await show(pf())
    await rows(w)[1]!.trigger('click')
    await w.find('button.new').trigger('click')
    await rows(w)[2]!.find('.trash').trigger('click')
    expect(sentCmd(pm, 'open_edit_profile')).toEqual([{ cmd: 'open_edit_profile', id: 2 }])
    expect(sentCmd(pm, 'open_add_profile')).toHaveLength(1)
    expect(sentCmd(pm, 'ask_delete_profile')).toEqual([{ cmd: 'ask_delete_profile', id: 3 }])
  })

  it('詳細資料：名稱，加上使用這個 profile 的 bookmark', async () => {
    const w = await show(pf())
    expect(w.find('h1').text()).toBe('Work')
    expect(val(w, '.f-name')).toBe('Work')
    expect(w.find('.f-url').exists()).toBe(false)
    expect(w.find('.contents .lbl').text()).toContain('（2）')
    expect(w.findAll('.uses li').map((li) => li.find('span').text())).toEqual(['Mail', 'Docs'])
  })

  it('沒有 bookmark 的 profile 顯示說明', async () => {
    const w = await show(pf({ selected: { kind: 'item', id: 3 } }))
    expect(w.find('.uses').exists()).toBe(false)
    expect(w.find('.contents').text()).toContain('還沒有 bookmark 使用這個 profile')
  })

  it('改名：有修改才能儲存，儲存送出 rename_profile', async () => {
    const w = await show(pf())
    expect(isDisabled(w, 'button.save')).toBe(true)
    await w.find('.f-name').setValue('Office')
    expect(rows(w)[0]!.find('.dot').exists()).toBe(true)
    await w.find('button.save').trigger('click')
    expect(sentCmd(pm, 'rename_profile')).toEqual([{ cmd: 'rename_profile', id: 1, name: 'Office' }])
  })

  it('改名失敗：錯誤顯示，輸入保留', async () => {
    const w = await show(pf())
    await w.find('.f-name').setValue('personal')
    await repush(pf({ error: '已有同名的 profile' }))
    expect(w.find('.err').text()).toBe('已有同名的 profile')
    expect(val(w, '.f-name')).toBe('personal')
  })

  it('刪除鈕送出 ask_delete_profile', async () => {
    const w = await show(pf())
    await w.find('button.remove').trigger('click')
    expect(sentCmd(pm, 'ask_delete_profile')).toEqual([{ cmd: 'ask_delete_profile', id: 1 }])
  })

  it('新增 profile 草稿：只有名稱，建立送出 add_profile', async () => {
    const w = await show(draft('profiles', null))
    expect(w.find('h1').text()).toBe('新增 Profile')
    expect(w.find('.f-url').exists()).toBe(false)
    expect(w.find('.contents').exists()).toBe(false)
    expect(rows(w)[0]!.find('.name').text()).toBe('未命名的 profile')
    await w.find('.f-name').setValue('Fresh')
    await w.find('button.create').trigger('click')
    expect(sentCmd(pm, 'add_profile')).toEqual([{ cmd: 'add_profile', name: 'Fresh' }])
  })

  it('新增 profile 失敗：草稿與輸入都保留', async () => {
    const w = await show(draft('profiles', null))
    await w.find('.f-name').setValue('work')
    await repush(draft('profiles', null, { error: '已有同名的 profile' }))
    expect(w.find('.err').text()).toBe('已有同名的 profile')
    expect(val(w, '.f-name')).toBe('work')
  })

  it('沒有 profile 時顯示空狀態', async () => {
    const w = await show(pf({ selected: { kind: 'none' } }), (s) => {
      s.profiles = []
      s.bookmarks = []
    })
    expect(w.find('.none').text()).toBe('還沒有 profile')
    expect(w.find('.empty').text()).toContain('還沒有 profile')
  })
})

describe('刪除確認', () => {
  const confirm = { title: '刪除 bookmark', message: '將刪除 bookmark「Mail」', pending: { what: 'delete_bookmark', id: 11 } } as const

  it('疊在面板上，面板的清單與選取都還在', async () => {
    const w = await show(bm({ confirm }))
    expect(w.find('.confirm h2').text()).toBe('刪除 bookmark')
    expect(w.find('.confirm p').text()).toBe('將刪除 bookmark「Mail」')
    expect(rows(w)).toHaveLength(4)
    expect(rows(w)[0]!.classes()).toContain('sel')
  })

  it('沒有確認框時不畫', async () => {
    expect((await show(bm())).find('.confirm').exists()).toBe(false)
  })

  it('確認只送 confirm，不帶任何要刪什麼的資料', async () => {
    const w = await show(bm({ confirm }))
    await w.find('.confirm .danger-fill').trigger('click')
    expect(sentCmd(pm, 'confirm')).toEqual([{ cmd: 'confirm' }])
  })

  it('取消送出 close_overlay（由 Rust 決定只關確認框）', async () => {
    const w = await show(bm({ confirm }))
    const cancel = w.findAll('.confirm button').find((b) => b.text() === '取消')!
    await cancel.trigger('click')
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(1)
    expect(sentCmd(pm, 'confirm')).toEqual([])
  })

  it('點確認框外的暗處也等於取消', async () => {
    const w = await show(bm({ confirm }))
    await w.find('.confirm-backdrop').trigger('mousedown')
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(1)
  })
})

describe('Esc 與點空白處', () => {
  it('Esc 送出 close_overlay', async () => {
    await show(bm())
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(1)
  })

  it('點背景空白處送出 close_overlay，點面板內不會', async () => {
    const w = await show(bm())
    await w.find('.dialog').trigger('mousedown')
    expect(sentCmd(pm, 'close_overlay')).toEqual([])
    await w.find('.backdrop').trigger('mousedown')
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(1)
  })

  it('右鍵不會跳出瀏覽器內建選單', async () => {
    const w = await show(bm())
    const ev = new MouseEvent('contextmenu', { bubbles: true, cancelable: true })
    w.find('.backdrop').element.dispatchEvent(ev)
    expect(ev.defaultPrevented).toBe(true)
  })
})

describe('profile 匯出匯入', () => {
  it('匯出送出目前的 profile，匯入不帶參數', async () => {
    const w = await show(pf())
    await w.find('button.export').trigger('click')
    await w.find('button.import').trigger('click')
    expect(sentCmd(pm, 'export_profile')).toEqual([{ cmd: 'export_profile', id: 1 }])
    expect(sentCmd(pm, 'import_profile')).toEqual([{ cmd: 'import_profile' }])
  })

  it('Bookmarks 分類沒有匯出匯入', async () => {
    const w = await show(bm())
    expect(w.find('button.export').exists()).toBe(false)
    expect(w.find('button.import').exists()).toBe(false)
  })

  it('顯示結果訊息；進行中蓋住面板', async () => {
    const w = await show(pf({ notice: '已匯出' }))
    expect(w.find('.notice').text()).toBe('已匯出')
    expect(w.find('.busy').exists()).toBe(false)
    await repush(pf({ notice: '匯出中', busy: true }))
    expect(w.find('.busy p').text()).toBe('匯出中')
  })
})

/** 在指定元素（或 window）上送一個 keydown。 */
const key = (target: EventTarget, k: string, init: KeyboardEventInit = {}) => target.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, ...init }))

describe('輸入法組字', () => {
  it('組字中按 Enter 是選字，不送出；組字結束後的 Enter 才送出', async () => {
    const w = await show(draft('bookmarks'))
    await w.find('.f-name').setValue('新聞')
    const el = w.find('.f-name').element
    key(el, 'Enter', { isComposing: true })
    key(el, 'Enter', { keyCode: 229 }) // WebKitGTK：isComposing 是 false，只有 keyCode 229
    expect(sentCmd(pm, 'save_bookmark')).toEqual([])
    key(el, 'Enter')
    expect(sentCmd(pm, 'save_bookmark')).toHaveLength(1)
  })

  it('網址欄也一樣：組字中的 Enter 不送出', async () => {
    const w = await show(bm())
    await w.find('.f-url').setValue('https://inbox.example.com')
    key(w.find('.f-url').element, 'Enter', { isComposing: true })
    expect(sentCmd(pm, 'save_bookmark')).toEqual([])
  })

  it('組字中按 Esc 是取消組字，不關面板；組字外的 Esc 才關', async () => {
    await show(bm())
    key(window, 'Escape', { isComposing: true })
    key(window, 'Escape', { keyCode: 229 })
    expect(sentCmd(pm, 'close_overlay')).toEqual([])
    key(window, 'Escape')
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(1)
  })

  it('組字中按 Esc 不會跳出放棄修改的確認框', async () => {
    const w = await show(bm())
    await w.find('.f-name').setValue('Inbox')
    key(window, 'Escape', { isComposing: true })
    await nextTick()
    expect(w.find('.discard').exists()).toBe(false)
  })
})

describe('未儲存的修改不會被無聲丟掉', () => {
  /** 開著 Mail，名稱改成 Inbox（尚未儲存）。 */
  async function edited() {
    const w = await show(bm())
    await w.find('.f-name').setValue('Inbox')
    return w
  }
  const noCmd = (name: string) => expect(sentCmd(pm, name)).toEqual([])

  it('Esc：先出現確認框，不關面板；繼續編輯會保留輸入', async () => {
    const w = await edited()
    key(window, 'Escape')
    await nextTick()
    expect(w.find('.discard').text()).toContain('放棄未儲存的修改？')
    noCmd('close_overlay')
    await w.find('.discard .keep').trigger('click')
    expect(w.find('.discard').exists()).toBe(false)
    expect(val(w, '.f-name')).toBe('Inbox')
    noCmd('close_overlay')
  })

  it('確認框開著時再按 Esc 等於繼續編輯，點確認框外的暗處也是', async () => {
    const w = await edited()
    key(window, 'Escape')
    await nextTick()
    key(window, 'Escape')
    await nextTick()
    expect(w.find('.discard').exists()).toBe(false)
    noCmd('close_overlay')
    key(window, 'Escape')
    await nextTick()
    await w.find('.discard').trigger('mousedown')
    expect(w.find('.discard').exists()).toBe(false)
    noCmd('close_overlay')
    expect(val(w, '.f-name')).toBe('Inbox')
  })

  it('放棄修改：才送出 close_overlay，輸入也還原成已存的內容', async () => {
    const w = await edited()
    key(window, 'Escape')
    await nextTick()
    await w.find('.discard .drop').trigger('click')
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(1)
    expect(val(w, '.f-name')).toBe('Mail')
    expect(w.find('.discard').exists()).toBe(false)
  })

  it('點背景空白處與右上角 ✕ 也一樣先問', async () => {
    const w = await edited()
    await w.find('.backdrop').trigger('mousedown')
    expect(w.find('.discard').exists()).toBe(true)
    await w.find('.discard .keep').trigger('click')
    await w.find('.titlebar .x').trigger('click')
    expect(w.find('.discard').exists()).toBe(true)
    noCmd('close_overlay')
  })

  it('換分類：先問，確定才送 open_manage', async () => {
    const w = await edited()
    await w.findAll('.cats button')[1]!.trigger('click')
    expect(w.find('.discard').exists()).toBe(true)
    noCmd('open_manage')
    await w.find('.discard .drop').trigger('click')
    expect(sentCmd(pm, 'open_manage')).toEqual([{ cmd: 'open_manage', tab: 'profiles' }])
  })

  it('換選另一列：先問，確定才送 open_edit_bookmark', async () => {
    const w = await edited()
    await rows(w)[1]!.trigger('click')
    expect(w.find('.discard').exists()).toBe(true)
    noCmd('open_edit_bookmark')
    await w.find('.discard .drop').trigger('click')
    expect(sentCmd(pm, 'open_edit_bookmark')).toEqual([{ cmd: 'open_edit_bookmark', id: 12 }])
  })

  it('點「新增」也先問', async () => {
    const w = await edited()
    await w.find('button.new').trigger('click')
    expect(w.find('.discard').exists()).toBe(true)
    noCmd('open_add_bookmark')
    await w.find('.discard .drop').trigger('click')
    expect(sentCmd(pm, 'open_add_bookmark')).toHaveLength(1)
  })

  it('點的就是目前這一項：不問，輸入也保留', async () => {
    const w = await edited()
    await rows(w)[0]!.trigger('click')
    expect(w.find('.discard').exists()).toBe(false)
    expect(sentCmd(pm, 'open_edit_bookmark')).toEqual([{ cmd: 'open_edit_bookmark', id: 11 }])
    expect(val(w, '.f-name')).toBe('Inbox')
  })

  it('沒有修改就不問，照舊直接關', async () => {
    const w = await show(bm())
    key(window, 'Escape')
    await nextTick()
    expect(w.find('.discard').exists()).toBe(false)
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(1)
  })

  it('存檔成功之後不再算未儲存，Esc 直接關', async () => {
    const w = await edited()
    await repush(bm(), (s) => (s.bookmarks[0]!.name = 'Inbox'))
    key(window, 'Escape')
    await nextTick()
    expect(w.find('.discard').exists()).toBe(false)
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(1)
  })

  it('新增草稿還沒打字：Esc 直接關', async () => {
    const w = await show(draft('bookmarks'))
    key(window, 'Escape')
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(1)
    expect(w.find('.discard').exists()).toBe(false)
  })

  it('新增草稿已經打字：Esc 先問，不關', async () => {
    const w = await show(draft('profiles', null))
    await w.find('.f-name').setValue('Fresh')
    key(window, 'Escape')
    await nextTick()
    expect(w.find('.discard').exists()).toBe(true)
    noCmd('close_overlay')
  })

  it('新增草稿上再按「新增」不會把草稿換掉，所以不問；明確的「取消」也不問', async () => {
    const w = await show(draft('bookmarks'))
    await w.find('.f-name').setValue('News')
    await w.find('button.new').trigger('click')
    expect(w.find('.discard').exists()).toBe(false)
    expect(sentCmd(pm, 'open_add_bookmark')).toHaveLength(1)
    await w.find('button.cancel').trigger('click')
    expect(w.find('.discard').exists()).toBe(false)
    expect(sentCmd(pm, 'open_manage')).toEqual([{ cmd: 'open_manage', tab: 'bookmarks' }])
  })

  it('Rust 的刪除確認框開著時，Esc 與取消只關它，不跳出放棄修改，輸入也留著', async () => {
    const w = await edited()
    await repush(bm({ confirm: { title: '刪除 bookmark', message: '將刪除 bookmark「Mail」', pending: { what: 'delete_bookmark', id: 11 } } }))
    expect(val(w, '.f-name')).toBe('Inbox')
    key(window, 'Escape')
    await nextTick()
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(1)
    expect(w.find('.discard').exists()).toBe(false)
  })

  it('放棄修改的確認框開著時，Enter 不會偷偷存檔', async () => {
    const w = await edited()
    key(window, 'Escape')
    await nextTick()
    key(w.find('.f-name').element, 'Enter')
    noCmd('save_bookmark')
  })

  it('Rust 推來不同的選取，等著的確認框就作廢', async () => {
    const w = await edited()
    key(window, 'Escape')
    await nextTick()
    expect(w.find('.discard').exists()).toBe(true)
    await repush(bm({ selected: { kind: 'item', id: 12 } }))
    expect(w.find('.discard').exists()).toBe(false)
    expect(val(w, '.f-name')).toBe('Docs')
  })
})

describe('匯出／匯入進行中的取消', () => {
  it('蓋板上有「取消」，點了只送 cancel_transfer（面板留著，結果由 Rust 回報）', async () => {
    const w = await show(pf({ notice: '匯出中：https://a.example.com', busy: true }))
    const btn = w.find('.busy .cancel-transfer')
    expect(btn.text()).toBe('取消')
    await btn.trigger('click')
    expect(sentCmd(pm, 'cancel_transfer')).toEqual([{ cmd: 'cancel_transfer' }])
    expect(sentCmd(pm, 'close_overlay')).toEqual([])
  })

  it('沒有在進行時沒有取消鈕；結束後蓋板與取消鈕一起消失', async () => {
    const w = await show(pf({ notice: '匯出中', busy: true }))
    expect(w.find('.cancel-transfer').exists()).toBe(true)
    await repush(pf({ notice: '已取消匯出，沒有寫出任何檔案。' }))
    expect(w.find('.busy').exists()).toBe(false)
    expect(w.find('.cancel-transfer').exists()).toBe(false)
    expect(w.find('.notice').text()).toBe('已取消匯出，沒有寫出任何檔案。')
  })

  it('進行中按 Esc 或點背景：送 close_overlay（Rust 視同取消），不跳出放棄修改', async () => {
    const w = await show(pf())
    await w.find('.f-name').setValue('Office') // 有未儲存的修改
    await repush(pf({ notice: '匯入中', busy: true }))
    key(window, 'Escape')
    await w.find('.backdrop').trigger('mousedown')
    await nextTick()
    expect(sentCmd(pm, 'close_overlay')).toHaveLength(2)
    expect(w.find('.discard').exists()).toBe(false)
  })

  it('進行中仍能送「取消」，不會被放棄修改的確認框擋住', async () => {
    const w = await show(pf())
    await w.find('.f-name').setValue('Office')
    await repush(pf({ notice: '匯出中', busy: true }))
    await w.find('.cancel-transfer').trigger('click')
    expect(sentCmd(pm, 'cancel_transfer')).toHaveLength(1)
    expect(w.find('.discard').exists()).toBe(false)
  })
})
