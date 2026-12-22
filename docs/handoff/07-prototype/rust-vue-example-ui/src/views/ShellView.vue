<script setup lang="ts">
import { computed } from 'vue'
import { Bridge } from '../core/bridge'
import { useSnapshot } from '../composables/useSnapshot'

const { snap } = useSnapshot()

const profileName = (id: number | null) => snap.value?.profiles.find((p) => p.id === id)?.name ?? ''
const visibleIds = computed(() => new Set(snap.value?.layout.panes.map((p) => p.profile_id)))
const focusedId = computed(() => snap.value?.layout.panes[snap.value.layout.focus]?.profile_id ?? null)

function onMenu(e: MouseEvent, id: number) {
  Bridge.send('open_bookmark_menu', { id, x: e.clientX, y: e.clientY })
}
</script>

<template>
  <div v-if="snap" class="root">
    <!-- 左側 bar：列出 bookmark，圖示是名稱開頭字母；底部 + 新增 -->
    <nav class="bar" :style="{ width: snap.layout.bar_w + 'px', height: snap.layout.height - snap.layout.status_h + 'px' }">
      <button
        v-for="b in snap.bookmarks"
        :key="b.id"
        class="bm"
        :class="{ in: visibleIds.has(b.profile_id), act: b.profile_id === focusedId }"
        :title="`${b.name} · ${profileName(b.profile_id)}`"
        @click="Bridge.send('open_bookmark', { id: b.id })"
        @contextmenu.prevent="onMenu($event, b.id)"
      >
        <span class="chip">{{ b.name.charAt(0).toUpperCase() }}</span>
      </button>
      <button class="bm add" title="新增 bookmark" @click="Bridge.send('open_add_bookmark')">+</button>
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
      <div class="url">
        <template v-if="p.profile_id !== null">
          <b>{{ profileName(p.profile_id) }}</b>
          <span>{{ p.url }}</span>
        </template>
        <span v-else>空窗格</span>
      </div>
      <div v-if="p.profile_id === null" class="empty">沒有更多 profile 可顯示<br />（到狀態列的 Profiles 新增）</div>
    </div>

    <footer class="status" :style="{ top: snap.layout.height - snap.layout.status_h + 'px', height: snap.layout.status_h + 'px' }">
      <span>{{ profileName(focusedId) || '—' }} · {{ snap.layout.count }} 格</span>
      <span class="r">
        <button @click="Bridge.send('open_profiles')">Profiles</button>
        <span class="sep">Layout</span>
        <button
          v-for="n in [1, 2, 4]"
          :key="n"
          :class="{ on: snap.layout.count === n }"
          @click="Bridge.send('set_layout', { count: n })"
        >
          {{ n }}
        </button>
      </span>
    </footer>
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
  top: 0;
  background: var(--bar);
  display: flex;
  flex-direction: column;
  align-items: center;
  padding-top: 6px;
  overflow: hidden auto;
}
.bm {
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
  border-left-color: #fff;
}
.bm.add {
  margin-top: auto;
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
.in .chip {
  background: var(--chip);
  color: #fff;
}
.pane {
  position: absolute;
  background: var(--bg);
  border-top: 1px solid transparent;
}
.pane.focus {
  border-top-color: var(--accent);
}
.url {
  height: 24px;
  background: var(--panel);
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 8px;
  font-size: 12px;
  color: #9d9d9d;
  border-bottom: 1px solid var(--line);
  white-space: nowrap;
  overflow: hidden;
}
.url b {
  color: #fff;
  font-weight: 500;
}
.empty {
  padding: 24px 16px;
  color: var(--muted);
  text-align: center;
}
.status {
  position: absolute;
  left: 0;
  right: 0;
  background: var(--accent);
  color: #fff;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 8px;
  font-size: 12px;
}
.status .r {
  display: flex;
  align-items: center;
  gap: 4px;
}
.status .sep {
  margin-left: 8px;
}
.status button {
  height: 18px;
  padding: 0 8px;
  border: 0;
  border-radius: 3px;
  background: none;
  color: #fff;
  font-size: 12px;
  cursor: pointer;
}
.status button.on {
  background: rgba(255, 255, 255, 0.25);
}
</style>
