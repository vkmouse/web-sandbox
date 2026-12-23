import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { enableAutoUnmount, mount, type VueWrapper } from '@vue/test-utils'
import { nextTick } from 'vue'
import ShellView from '../ShellView.vue'
import { moveTo } from '../../core/reorder'
import { installIpc, makeSnapshot, push, sentCmd, type PostMessage } from '../../test-support/ipc'
import type { Snapshot } from '../../types'

let pm: PostMessage

beforeEach(() => {
  pm = installIpc()
})
// 排序監聽掛在 window 上，每個測試後要卸載。
enableAutoUnmount(afterEach)

const expanded = () => {
  const s = makeSnapshot()
  s.layout.bar_expanded = true
  return s
}

async function show(snapshot: Snapshot = expanded()): Promise<VueWrapper> {
  const w = mount(ShellView, { attachTo: document.body })
  push(snapshot)
  await nextTick()
  // jsdom 沒有版面：每列高 40，依目前 DOM 順序排。
  for (const row of w.findAll('.row')) {
    const el = row.element
    el.getBoundingClientRect = () => ({ top: [...el.parentElement!.querySelectorAll('.row')].indexOf(el) * 40, height: 40 }) as DOMRect
  }
  return w
}

const names = (w: VueWrapper) => w.findAll('.bm:not(.settings) .alias').map((a) => a.text())
const orders = () => sentCmd(pm, 'reorder_bookmarks').map((m) => m.ids)
const grip = (w: VueWrapper, id: number) => w.find(`.row[data-id="${id}"] .grip`)
const bm = (w: VueWrapper, id: number) => w.find(`.row[data-id="${id}"] .bm`)

async function pointer(type: string, init: MouseEventInit & { pointerId?: number } = {}) {
  const e = new MouseEvent(type, { bubbles: true, ...init })
  Object.defineProperty(e, 'pointerId', { value: init.pointerId ?? 1 })
  window.dispatchEvent(e)
  await nextTick()
}

async function press(w: VueWrapper, id: number, button = 0) {
  const e = new MouseEvent('pointerdown', { bubbles: true, cancelable: true, button, buttons: 1 })
  Object.defineProperty(e, 'pointerId', { value: 1 })
  grip(w, id).element.dispatchEvent(e)
  await nextTick()
}

async function keydown(target: Element | Window, key: string, altKey = false) {
  target.dispatchEvent(new KeyboardEvent('keydown', { key, altKey, bubbles: true, cancelable: true }))
  await nextTick()
}

describe('moveTo', () => {
  it('移到指定位置，超出範圍停在頭尾，不認得的 id 不動', () => {
    expect(moveTo([1, 2, 3], 3, 0)).toEqual([3, 1, 2])
    expect(moveTo([1, 2, 3], 1, 9)).toEqual([2, 3, 1])
    expect(moveTo([1, 2, 3], 2, -1)).toEqual([2, 1, 3])
    expect(moveTo([1, 2, 3], 9, 0)).toEqual([1, 2, 3])
  })
})

describe('拖曳排序', () => {
  it('摺疊時沒有把手，照推來的順序顯示', async () => {
    const s = makeSnapshot()
    s.bookmarks.reverse()
    const w = await show(s)
    expect(w.find('.grip').exists()).toBe(false)
    expect(names(w)).toEqual(['Cart', 'Video', 'Docs', 'Mail'])
  })

  it('展開時每個 bookmark 都有把手', async () => {
    const w = await show()
    expect(w.findAll('.grip')).toHaveLength(4)
  })

  it('拖曳中即時預覽，放開才送出完整順序，不觸發開啟', async () => {
    const w = await show()
    await press(w, 14)
    await pointer('pointermove', { clientY: 5, buttons: 1 })
    expect(names(w)).toEqual(['Cart', 'Mail', 'Docs', 'Video'])
    expect(orders()).toEqual([])
    await pointer('pointerup', { button: 0 })
    expect(orders()).toEqual([[14, 11, 12, 13]])
    expect(names(w)).toEqual(['Cart', 'Mail', 'Docs', 'Video'])
    expect(sentCmd(pm, 'open_bookmark')).toEqual([])
  })

  it('往下拖到最後', async () => {
    const w = await show()
    await press(w, 11)
    await pointer('pointermove', { clientY: 500, buttons: 1 })
    await pointer('pointerup', { button: 0 })
    expect(orders()).toEqual([[12, 13, 14, 11]])
  })

  it('沒移動就放開不送出', async () => {
    const w = await show()
    await press(w, 12)
    await pointer('pointerup', { button: 0 })
    expect(orders()).toEqual([])
  })

  it.each(['Escape', 'pointercancel', 'blur', '放開事件遺失'])('%s：還原且不送出', async (how) => {
    const w = await show()
    await press(w, 14)
    await pointer('pointermove', { clientY: 5, buttons: 1 })
    if (how === 'Escape') await keydown(window, 'Escape')
    else if (how === 'blur') await pointer('blur')
    else if (how === 'pointercancel') await pointer('pointercancel')
    else await pointer('pointermove', { clientY: 5, buttons: 0 })
    expect(names(w)).toEqual(['Mail', 'Docs', 'Video', 'Cart'])
    await pointer('pointerup', { button: 0 })
    expect(orders()).toEqual([])
  })

  it('拖曳中按右鍵或點擊 bookmark 不會關閉或開啟', async () => {
    const w = await show()
    await press(w, 14)
    await bm(w, 11).trigger('contextmenu')
    await bm(w, 12).trigger('click')
    expect(sentCmd(pm, 'close_bookmark')).toEqual([])
    expect(sentCmd(pm, 'open_bookmark')).toEqual([])
  })

  it('右鍵按把手不開始拖曳', async () => {
    const w = await show()
    await press(w, 14, 2)
    await pointer('pointermove', { clientY: 5, buttons: 1 })
    expect(names(w)).toEqual(['Mail', 'Docs', 'Video', 'Cart'])
  })

  it('拖曳中清單增減或側邊欄摺疊就取消', async () => {
    const w = await show()
    await press(w, 14)
    await pointer('pointermove', { clientY: 5, buttons: 1 })
    push(makeSnapshot())
    await nextTick()
    await pointer('pointerup', { button: 0 })
    expect(names(w)).toEqual(['Mail', 'Docs', 'Video', 'Cart'])
    expect(orders()).toEqual([])
  })

  it('送出後以 Rust 推回的順序為準（寫入失敗時回到原順序）', async () => {
    const w = await show()
    await press(w, 14)
    await pointer('pointermove', { clientY: 5, buttons: 1 })
    await pointer('pointerup', { button: 0 })
    push(expanded())
    await nextTick()
    expect(names(w)).toEqual(['Mail', 'Docs', 'Video', 'Cart'])
  })
})

describe('Alt+↑/↓', () => {
  it('移動有焦點的 bookmark 並保留焦點，連按以最新順序計算', async () => {
    const w = await show()
    const el = bm(w, 13).element as HTMLElement
    el.focus()
    await keydown(el, 'ArrowUp', true)
    await keydown(el, 'ArrowUp', true)
    expect(orders()).toEqual([
      [11, 13, 12, 14],
      [13, 11, 12, 14],
    ])
    expect(document.activeElement).toBe(el)
  })

  it('焦點不在清單上時移動選取中的 bookmark', async () => {
    await show()
    await keydown(window, 'ArrowDown', true)
    expect(orders()).toEqual([[12, 11, 13, 14]])
  })

  it('已在頭尾、沒按 Alt、側邊欄摺疊時不送出', async () => {
    const w = await show()
    await keydown(bm(w, 11).element, 'ArrowUp', true)
    await keydown(bm(w, 14).element, 'ArrowDown', true)
    await keydown(bm(w, 12).element, 'ArrowDown')
    push(makeSnapshot())
    await nextTick()
    await keydown(window, 'ArrowDown', true)
    expect(orders()).toEqual([])
  })
})
