<script setup lang="ts">
import { computed } from 'vue'
import { Bridge } from '../core/bridge'
import { shortLabels } from '../core/shortLabel'
import { useSnapshot } from '../composables/useSnapshot'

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
/** 折疊時圖示裡的短標籤。 */
const shorts = computed(() => shortLabels(snap.value?.bookmarks ?? [], snap.value?.profiles ?? []))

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

/** 右鍵：關閉運行中的頁面。 */
function closeBookmark(id: number) {
  if (running.value.has(id)) Bridge.send('close_bookmark', { id })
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

    <!-- 左側 bar：列出 bookmark，展開時圖示是名稱開頭字母、摺疊時是短標籤，運行中的圖示是亮的：在畫面上的標出第幾格，在背景的標綠點；底部 ⚙ 開設定面板 -->
    <nav v-if="!snap.layout.fullscreen" class="bar" :class="{ open: snap.layout.bar_expanded }" :style="{ width: snap.layout.bar_w + 'px', top: snap.layout.title_h + 'px', height: snap.layout.height - snap.layout.title_h + 'px' }">
      <button
        v-for="b in snap.bookmarks"
        :key="b.id"
        class="bm"
        :class="{ run: running.has(b.id), act: b.id === focusedId }"
        :title="`${b.name} · ${profileName(b.profile_id)} · ${running.has(b.id) ? '運行中（右鍵關閉）' : '未運行'}`"
        @click="Bridge.send('open_bookmark', { id: b.id })"
        @contextmenu.prevent="closeBookmark(b.id)"
      >
        <span v-if="snap.layout.bar_expanded" class="chip">{{ b.name.charAt(0).toUpperCase() }}</span>
        <span v-else class="chip short">
          <span v-if="shorts.get(b.id)!.tag" class="tag">{{ shorts.get(b.id)!.tag }}</span>
          <span class="code">{{ shorts.get(b.id)!.text }}</span>
        </span>
        <span v-if="snap.layout.bar_expanded" class="label">
          <span class="name">{{ b.name }}</span>
          <span class="profile">{{ profileName(b.profile_id) }}</span>
        </span>
        <span v-if="paneIndexOf.has(b.id)" class="idx">{{ paneIndexOf.get(b.id)! + 1 }}</span>
        <span v-else-if="running.has(b.id)" class="live"></span>
      </button>
      <button class="bm settings" title="設定" aria-label="設定" @click="Bridge.send('open_manage', { tab: 'bookmarks' })">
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
      <div v-if="!snap.layout.fullscreen" class="url">
        <span>{{ p.url }}</span>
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
  background: var(--bar);
  display: flex;
  flex-direction: column;
  align-items: center;
  padding-top: 6px;
  overflow: hidden auto;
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
.bar.open {
  align-items: stretch;
  background: var(--panel);
  border-right: 1px solid var(--line);
}
.bar.open .bm:not(.settings) {
  width: 100%;
  justify-content: flex-start;
  gap: 8px;
  padding: 0 36px 0 8px;
  text-align: left;
}
.bar.open .bm:hover:not(.settings) {
  background: var(--hover);
}
.bar.open .bm.act {
  background: #37373d;
}
.bar.open .chip {
  flex: none;
}
.bar.open .idx,
.bar.open .live {
  right: 10px;
  bottom: 15px;
}
.label {
  min-width: 0;
  display: flex;
  flex-direction: column;
}
.name,
.profile {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.name {
  font-size: 13px;
  color: var(--text);
}
.profile {
  font-size: 11px;
  color: var(--muted);
}
.bm {
  position: relative;
  width: 48px;
  height: 44px;
  flex: none;
  border: 0;
  border-left: 2px solid transparent;
  background: none;
  display: flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  color: var(--muted);
  font-size: 20px;
}
.bm.act {
  border-left-color: var(--accent);
}
.bm.settings {
  margin-top: auto;
  margin-bottom: 4px;
}
.bm.settings:hover {
  color: #fff;
}
.chip {
  width: 28px;
  height: 28px;
  border-radius: 50%;
  background: var(--chip-off);
  color: #7a7a7a;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 13px;
  font-weight: 500;
}
.run .chip {
  background: var(--chip);
  color: #fff;
}
/* 摺疊時改用圓角方形放短標籤，bar 寬度不變。 */
.chip.short {
  width: 36px;
  height: 32px;
  border-radius: 8px;
  flex-direction: column;
  font-size: 11px;
  line-height: 12px;
  white-space: nowrap;
}
.tag {
  font-size: 9px;
  line-height: 10px;
  opacity: 0.75;
}
.idx {
  position: absolute;
  right: 6px;
  bottom: 4px;
  min-width: 14px;
  height: 14px;
  padding: 0 3px;
  border-radius: 7px;
  background: var(--accent);
  color: #fff;
  font-size: 10px;
  line-height: 14px;
  text-align: center;
}
.live {
  position: absolute;
  right: 8px;
  bottom: 6px;
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: var(--running);
}
.bar:not(.open) .idx,
.bar:not(.open) .live {
  right: 1px;
  bottom: 0;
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
