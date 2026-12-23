import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type Ref } from 'vue'
import { Bridge } from '../core/bridge'
import { moveTo } from '../core/reorder'
import type { Snapshot } from '../types'

/**
 * 側邊欄 bookmark 排序：拖曳把手（即時預覽、放開才送出、Esc 取消）與 Alt+↑/↓。
 * 只在側邊欄展開時可用。每次送出完整的 id 順序，由 Rust 驗證並寫入。
 */
export function useReorder(snap: Ref<Snapshot | null>, nav: Ref<HTMLElement | null>, focusedId: Ref<number | null>) {
  /** 預覽中（或已送出、狀態還沒回來）的順序。 */
  const order = ref<number[] | null>(null)
  const drag = ref<{ id: number; pointerId: number; from: number[] } | null>(null)

  const list = computed(() => {
    const all = snap.value?.bookmarks ?? []
    if (!order.value) return all
    const byId = new Map(all.map((b) => [b.id, b]))
    return order.value.flatMap((id) => byId.get(id) ?? [])
  })
  const ids = () => list.value.map((b) => b.id)

  const enabled = () => {
    const s = snap.value
    return !!s && !!s.layout.bar_expanded && !s.layout.fullscreen && !s.overlay
  }

  function submit(next: number[]) {
    order.value = next
    Bridge.send('reorder_bookmarks', { ids: next })
  }

  function move(e: PointerEvent) {
    const d = drag.value
    if (!d || e.pointerId !== d.pointerId || !nav.value) return
    // 放開的事件掉了（例如落在別的 WebView 上）就當取消。
    if (!(e.buttons & 1)) return cancel()
    const above = [...nav.value.querySelectorAll<HTMLElement>('.row')].filter((row) => {
      if (Number(row.dataset.id) === d.id) return false
      const r = row.getBoundingClientRect()
      return r.top + r.height / 2 < e.clientY
    }).length
    order.value = moveTo(ids(), d.id, above)
  }

  function stop() {
    const d = drag.value
    if (!d) return
    drag.value = null
    window.removeEventListener('pointermove', move)
    window.removeEventListener('pointerup', drop)
    window.removeEventListener('pointercancel', cancel)
    window.removeEventListener('blur', cancel)
    if (nav.value?.hasPointerCapture?.(d.pointerId)) nav.value.releasePointerCapture(d.pointerId)
  }

  function cancel() {
    stop()
    order.value = null
  }

  function drop(e: PointerEvent) {
    const d = drag.value
    if (!d || e.pointerId !== d.pointerId || e.button !== 0) return
    const next = ids()
    stop()
    if (next.join() === d.from.join()) order.value = null
    else submit(next)
  }

  function start(id: number, e: PointerEvent) {
    if (e.button !== 0 || drag.value || !enabled()) return
    // 避免拖曳時選取文字；焦點要自己給，之後才收得到 Esc 與 Alt+方向鍵。
    e.preventDefault()
    ;(e.currentTarget as HTMLElement).focus()
    drag.value = { id, pointerId: e.pointerId, from: ids() }
    // 抓在 nav 上：列在預覽時會搬動，抓在把手上會遺失。放開時的 click 也就不會落在 bookmark 上。
    nav.value?.setPointerCapture?.(e.pointerId)
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', drop)
    window.addEventListener('pointercancel', cancel)
    window.addEventListener('blur', cancel)
  }

  /** Alt+↑/↓：移動有鍵盤焦點的 bookmark；焦點不在任何一列時移動選取中的那個。 */
  async function key(e: KeyboardEvent) {
    if (drag.value) {
      if (e.key === 'Escape') {
        e.preventDefault()
        cancel()
      }
      return
    }
    const step = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0
    if (!step || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || !enabled()) return
    const target = e.target instanceof HTMLElement ? e.target : null
    if (target?.closest('input, textarea, select')) return
    const row = target?.closest<HTMLElement>('.row')
    const id = row ? Number(row.dataset.id) : focusedId.value
    const current = ids()
    if (id === null || !current.includes(id)) return
    e.preventDefault()
    const next = moveTo(current, id, current.indexOf(id) + step)
    if (next.join() === current.join()) return
    submit(next)
    // 搬動 DOM 節點會讓焦點掉到 body。
    await nextTick()
    if (row) target?.focus()
  }

  watch(snap, (now) => {
    const d = drag.value
    // 沒在拖曳：以 Rust 的順序為準（寫入失敗時這裡會回到原順序）。
    if (!d) order.value = null
    else if (!now || !enabled() || now.bookmarks.map((b) => b.id).sort().join() !== [...d.from].sort().join()) cancel()
  })

  onMounted(() => window.addEventListener('keydown', key))
  onBeforeUnmount(() => {
    window.removeEventListener('keydown', key)
    cancel()
  })

  return { list, dragging: computed(() => drag.value?.id ?? null), start }
}
