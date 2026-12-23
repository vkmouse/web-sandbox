<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { Bridge } from '../core/bridge'
import { useSnapshot } from '../composables/useSnapshot'
import { useReorder } from '../composables/useReorder'
import { toUrl } from '../core/address'
import BookmarkRow from './BookmarkRow.vue'
import type { PaneInfo } from '../types'

const { snap } = useSnapshot()

const profileName = (id: number) => snap.value?.profiles.find((p) => p.id === id)?.name ?? ''
/** bookmark 目前顯示在第幾格（0 起算）；不在畫面上的沒有。 */
const paneIndexOf = computed(() => {
  const m = new Map<number, number>()
  snap.value?.layout.panes.forEach((p) => {
    if (p.bookmark_id !== null) m.set(p.bookmark_id, p.index)
  })
  return m
})
const focusedId = computed(() => snap.value?.layout.panes[snap.value.layout.focus]?.bookmark_id ?? null)
const running = computed(() => new Set(snap.value?.loaded))
/** 只有一格時編號恆為 1，和選取標示重複，所以不標。 */
const paneNumber = (id: number) => {
  const index = paneIndexOf.value.get(id)
  return index === undefined || snap.value?.layout.count === 1 ? null : index + 1
}
/** 版面切換鈕的循環順序：1 → 2 → 4 → 1。 */
const nextCount = computed(() => ({ 1: 2, 2: 4 })[snap.value?.layout.count ?? 0] ?? 1)

/**
 * 標題列空白處按住並移動超過幾個像素才開始拖曳視窗。一按下就拖曳的話，
 * 視窗管理員會接手指標，第二下湊不成雙擊（雙擊要切換最大化）。
 */
function dragTitle(down: MouseEvent) {
  const stop = () => {
    window.removeEventListener('mousemove', move)
    window.removeEventListener('mouseup', stop)
  }
  const move = (e: MouseEvent) => {
    if (!(e.buttons & 1)) return stop()
    if (Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) < 4) return
    stop()
    Bridge.send('window_drag')
  }
  window.addEventListener('mousemove', move)
  window.addEventListener('mouseup', stop)
}

/** 正在輸入的網址列。`text` 只由使用者改，頁面網址變化不會蓋掉它。 */
const editing = ref<{ index: number; bookmarkId: number | null; text: string; error: string } | null>(null)
const addressInput = ref<HTMLInputElement[]>([])

/** 網址列按下滑鼠。不讓事件傳到窗格：`focus_pane` 會把焦點交給頁面，輸入框會立刻失焦。 */
async function barDown(p: PaneInfo, e: MouseEvent) {
  // 點在輸入框上：交給瀏覽器移游標、選字。
  if (e.target instanceof HTMLInputElement) return
  e.preventDefault()
  if (e.button !== 0) return
  if (editing.value?.index !== p.index) {
    editing.value = { index: p.index, bookmarkId: p.bookmark_id, text: p.url, error: '' }
    Bridge.send('focus_address', { index: p.index })
    await nextTick()
    addressInput.value[0]?.select()
  }
  addressInput.value[0]?.focus()
}

function cancelEdit() {
  editing.value = null
}

/** 換到另一格編輯時，舊輸入框被移除也會觸發 blur，不能因此取消新的那一格。 */
function addressBlur(index: number) {
  if (editing.value?.index === index) cancelEdit()
}

function addressKey(e: KeyboardEvent) {
  const edit = editing.value
  // 組字中的 Enter／Esc 是給輸入法的（keyCode 229 涵蓋先送 compositionend 的瀏覽器）。
  if (!edit || e.isComposing || e.keyCode === 229) return
  if (e.key === 'Escape') {
    e.preventDefault()
    cancelEdit()
    // 把焦點還給頁面。
    Bridge.send('focus_pane', { index: edit.index })
    return
  }
  if (e.key !== 'Enter') return
  e.preventDefault()
  const target = toUrl(edit.text)
  if ('error' in target) {
    edit.error = target.error
    return
  }
  if (edit.bookmarkId === null) {
    const same = snap.value?.bookmarks.filter((b) => {
      const saved = toUrl(b.url)
      return 'url' in saved && saved.url === target.url
    })
    if (same?.length !== 1) {
      edit.error = same?.length ? '多個 bookmark 是這個網址，請從左側點選' : '空窗格只能開已存成 bookmark 的網址'
      return
    }
  }
  cancelEdit()
  Bridge.send('navigate_pane', { index: edit.index, url: target.url })
}

// 編輯的窗格被換掉內容、移除、切走，或網址列被蓋住時，放棄輸入。
watch(snap, (now, before) => {
  const edit = editing.value
  if (!edit || !now) return
  const { layout, overlay } = now
  const pane = layout.panes[edit.index]
  // 只看「選取窗格換到別格」：剛點下去時，選取還沒換過來的舊狀態不算。
  const movedAway = layout.focus !== before?.layout.focus && layout.focus !== edit.index
  if (!pane || pane.bookmark_id !== edit.bookmarkId || movedAway || overlay || layout.fullscreen) cancelEdit()
})

const nav = ref<HTMLElement | null>(null)
const { list, dragging, start: startDrag } = useReorder(snap, nav, focusedId)

function openBookmark(id: number) {
  if (dragging.value === null) Bridge.send('open_bookmark', { id })
}

/** 右鍵：關閉運行中的頁面。拖曳中不動作。 */
function closeBookmark(id: number) {
  if (dragging.value === null && running.value.has(id)) Bridge.send('close_bookmark', { id })
}
</script>

<template>
  <div v-if="snap" class="root">
    <!-- 自繪標題列：空白處拖曳視窗、雙擊最大化；右側是側邊欄、版面切換與視窗控制鈕 -->
    <header v-if="!snap.layout.fullscreen" class="titlebar" :style="{ height: snap.layout.title_h + 'px' }">
      <div class="drag" @mousedown.left="dragTitle" @dblclick="Bridge.send('window_toggle_maximize')"></div>
      <div class="actions">
        <button
          class="tb toggle"
          :disabled="!!snap.overlay"
          :title="snap.layout.bar_expanded ? '摺疊側邊欄' : '展開側邊欄'"
          :aria-label="snap.layout.bar_expanded ? '摺疊側邊欄' : '展開側邊欄'"
          :aria-expanded="!!snap.layout.bar_expanded"
          @click="Bridge.send('toggle_sidebar')"
        >
          <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.2" aria-hidden="true">
            <rect x="1.5" y="2.5" width="13" height="11" rx="1" />
            <path d="M6 2.5v11" />
            <rect v-if="snap.layout.bar_expanded" x="2" y="3" width="4" height="10" fill="currentColor" stroke="none" />
          </svg>
        </button>
        <button
          class="tb toggle layout"
          :disabled="!!snap.overlay"
          :title="`版面：${snap.layout.count} 格（點擊切換為 ${nextCount} 格）`"
          :aria-label="`版面：${snap.layout.count} 格（點擊切換為 ${nextCount} 格）`"
          :data-count="snap.layout.count"
          @click="Bridge.send('set_layout', { count: nextCount })"
        >
          <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.2" aria-hidden="true">
            <rect x="1.5" y="2.5" width="13" height="11" rx="1" />
            <path v-if="snap.layout.count > 1" d="M8 2.5v11" />
            <path v-if="snap.layout.count === 4" d="M1.5 8h13" />
          </svg>
        </button>
      </div>
      <button class="tb win minimize" title="最小化" aria-label="最小化" @click="Bridge.send('window_minimize')">
        <svg viewBox="0 0 10 10" width="10" height="10" stroke="currentColor" fill="none" aria-hidden="true"><path d="M0 5.5h10" /></svg>
      </button>
      <button
        class="tb win maximize"
        :title="snap.layout.maximized ? '還原' : '最大化'"
        :aria-label="snap.layout.maximized ? '還原' : '最大化'"
        @click="Bridge.send('window_toggle_maximize')"
      >
        <svg viewBox="0 0 10 10" width="10" height="10" stroke="currentColor" fill="none" aria-hidden="true">
          <path v-if="snap.layout.maximized" d="M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" />
          <path v-else d="M.5 .5h9v9h-9z" />
        </svg>
      </button>
      <button class="tb win close" title="關閉" aria-label="關閉" @click="Bridge.send('window_close')">
        <svg viewBox="0 0 10 10" width="10" height="10" stroke="currentColor" fill="none" aria-hidden="true"><path d="M0 0l10 10M10 0L0 10" /></svg>
      </button>
      <template v-if="!snap.layout.maximized">
        <div
          v-for="edge in ['north', 'north_west', 'north_east']"
          :key="edge"
          class="resize"
          :class="edge"
          @mousedown.left="Bridge.send('window_resize', { edge })"
        ></div>
      </template>
    </header>

    <!-- 左側 bar：列出 bookmark（別名，沒有別名時完整名稱）；底部 ⚙ 開設定面板 -->
    <nav v-if="!snap.layout.fullscreen" ref="nav" class="bar" :class="{ open: snap.layout.bar_expanded, sorting: dragging !== null }" :style="{ width: snap.layout.bar_w + 'px', top: snap.layout.title_h + 'px', height: snap.layout.height - snap.layout.title_h + 'px' }">
      <BookmarkRow
        v-for="b in list"
        :id="b.id"
        :key="b.id"
        :label="b.alias || b.name"
        :title="`${b.name} · ${profileName(b.profile_id)} · ${running.has(b.id) ? '運行中（右鍵關閉）' : '未運行'}`"
        :expanded="!!snap.layout.bar_expanded"
        :running="running.has(b.id)"
        :active="b.id === focusedId"
        :dragged="b.id === dragging"
        :disabled="!!snap.overlay"
        :pane="paneNumber(b.id)"
        :background="running.has(b.id) && !paneIndexOf.has(b.id)"
        @open="openBookmark(b.id)"
        @close="closeBookmark(b.id)"
        @drag="startDrag(b.id, $event)"
      />
      <button class="settings" title="設定" aria-label="設定" @click="Bridge.send('open_manage', { tab: 'bookmarks' })">
        <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <circle cx="12" cy="12" r="3" />
          <path
            d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"
          />
        </svg>
      </button>
    </nav>

    <!-- 窗格：這裡只畫 24px 網址列；下方頁面區是 Rust 疊上去的獨立 WebView -->
    <div
      v-for="p in snap.layout.panes"
      :key="p.index"
      class="pane"
      :class="{ focus: p.index === snap.layout.focus }"
      :style="{ left: p.x + 'px', top: p.y + 'px', width: p.w + 'px', height: p.h + 'px' }"
      @mousedown="Bridge.send('focus_pane', { index: p.index })"
    >
      <div v-if="!snap.layout.fullscreen" class="url" @mousedown.stop="barDown(p, $event)">
        <template v-if="editing?.index === p.index">
          <input
            ref="addressInput"
            v-model="editing.text"
            class="address"
            :class="{ invalid: editing.error }"
            aria-label="網址"
            :aria-invalid="!!editing.error"
            spellcheck="false"
            autocomplete="off"
            autocapitalize="off"
            @input="editing.error = ''"
            @keydown="addressKey"
            @blur="addressBlur(p.index)"
          />
          <span v-if="editing.error" class="address-error" role="alert">{{ editing.error }}</span>
        </template>
        <span v-else>{{ p.url }}</span>
      </div>
      <div v-if="p.bookmark_id === null" class="empty">
        {{ snap.layout.fullscreen ? '按 F11 離開全螢幕' : '點左側 bookmark 載入' }}
      </div>
    </div>

  </div>
</template>

<style scoped>
.root {
  position: fixed;
  inset: 0;
  background: var(--bg);
}
.bar {
  position: absolute;
  left: 0;
  background: var(--panel);
  border-right: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  align-items: stretch;
  padding-top: 6px;
  overflow: hidden auto;
  scrollbar-width: none;
}
.bar.open {
  scrollbar-width: thin;
}
.titlebar {
  position: absolute;
  left: 0;
  right: 0;
  top: 0;
  display: flex;
  background: var(--panel);
  border-bottom: 1px solid var(--line);
  user-select: none;
}
.drag {
  flex: 1;
}
.actions {
  display: flex;
  margin-right: 8px;
}
.tb {
  flex: none;
  width: 36px;
  height: 100%;
  padding: 0;
  border: 0;
  background: none;
  color: var(--muted);
  display: flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
}
.tb.win {
  width: 46px;
  color: var(--text);
}
.tb:hover:not(:disabled) {
  background: var(--hover);
  color: #fff;
}
.tb:disabled {
  opacity: 0.4;
  cursor: default;
}
.tb.close:hover {
  background: var(--danger);
}
.resize {
  position: absolute;
  top: 0;
  height: 4px;
}
.resize.north {
  left: 8px;
  right: 8px;
  cursor: ns-resize;
}
.resize.north_west {
  left: 0;
  width: 8px;
  cursor: nwse-resize;
}
.resize.north_east {
  right: 0;
  width: 8px;
  cursor: nesw-resize;
}
.settings {
  flex: none;
  height: var(--row-h);
  margin-top: auto;
  padding: 0;
  border: 0;
  background: none;
  color: var(--muted);
  display: flex;
  align-items: center;
  justify-content: flex-start;
  padding-left: calc(var(--grip-w) + 4px);
  cursor: pointer;
}
.bar.open .settings {
  justify-content: flex-start;
  padding-left: calc(var(--grip-w) + 4px);
}
.settings:hover {
  background: var(--hover);
  color: var(--text-strong);
}
.settings svg {
  width: 18px;
  height: 18px;
}
.bar.sorting,
.bar.sorting :deep(*) {
  cursor: grabbing;
  user-select: none;
}
.pane {
  position: absolute;
  background: var(--bg);
}
.url {
  height: 24px;
  background: var(--panel);
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 8px;
  font-size: 12px;
  color: var(--text);
  border-bottom: 1px solid var(--line);
  white-space: nowrap;
  overflow: hidden;
  cursor: text;
}
/* 網址列只有 24px，下方被頁面 WebView 蓋住，錯誤訊息要放在同一列。 */
.address {
  flex: 1;
  min-width: 0;
  height: 20px;
  padding: 0 4px;
  border: 1px solid var(--accent);
  border-radius: 3px;
  background: var(--bg);
  color: var(--text);
  font: inherit;
  outline: none;
}
.address.invalid {
  border-color: var(--danger);
}
.address-error {
  color: var(--danger);
}
/* 邊框疊在窗格上而不佔版面；頁面 WebView 由 Rust 內縮 1px 讓出位置。 */
.pane::after {
  content: '';
  position: absolute;
  inset: 0;
  border: 1px solid transparent;
  pointer-events: none;
}
.pane.focus::after {
  border-color: var(--pane-focus);
}
.pane:not(.focus) .url {
  color: var(--muted);
}
.pane:not(.focus) .empty {
  opacity: 0.7;
}
.empty {
  padding: 24px 16px;
  color: var(--muted);
  text-align: center;
}
</style>
