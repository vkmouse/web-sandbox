<script setup lang="ts">
defineProps<{
  id: number
  label: string
  title: string
  expanded: boolean
  running: boolean
  active: boolean
  dragged: boolean
  disabled: boolean
  /** 目前顯示在第幾格（1 起算）；null 表示不標編號。 */
  pane: number | null
  /** 運行中但不在任何窗格。 */
  background: boolean
}>()

defineEmits<{ open: []; close: []; drag: [e: PointerEvent] }>()
</script>

<template>
  <div class="row" :class="{ act: active, dragged }" :data-id="id">
    <!-- 左欄固定寬：狀態標記在這裡，展開時把手 hover 覆蓋同一位置，別名不位移。 -->
    <span class="lead">
      <span v-if="pane !== null" class="idx">{{ pane }}</span>
      <span v-else-if="background" class="live"></span>
      <button
        v-if="expanded"
        class="grip"
        :disabled="disabled"
        title="拖曳排序（Alt+↑/↓ 移動）"
        :aria-label="`排序 ${label}：拖曳，或按 Alt+上下鍵`"
        @pointerdown="$emit('drag', $event)"
        @contextmenu.prevent
      >
        <svg viewBox="0 0 6 12" width="6" height="12" fill="currentColor" aria-hidden="true">
          <circle cx="1.5" cy="1.5" r="1.1" /><circle cx="4.5" cy="1.5" r="1.1" />
          <circle cx="1.5" cy="6" r="1.1" /><circle cx="4.5" cy="6" r="1.1" />
          <circle cx="1.5" cy="10.5" r="1.1" /><circle cx="4.5" cy="10.5" r="1.1" />
        </svg>
      </button>
    </span>
    <button class="bm" :class="{ run: running, act: active }" :title="title" @click="$emit('open')" @contextmenu.prevent="$emit('close')">
      <span class="alias">{{ label }}</span>
    </button>
  </div>
</template>

<style scoped>
/* 摺疊與展開同一列高、同一左欄、同一字級：別名位置不隨切換跳動。 */
.row {
  display: flex;
  flex: none;
  align-self: stretch;
  height: var(--row-h);
  border-left: 2px solid transparent;
}
.row:hover {
  background: var(--hover);
}
.row.act {
  background: var(--selected);
  border-left-color: var(--accent);
}
.row.dragged {
  background: var(--hover);
  outline: 1px dashed var(--accent);
  outline-offset: -1px;
}
button {
  border: 0;
  background: none;
  padding: 0;
  cursor: pointer;
}
button:focus-visible {
  outline: 1px solid var(--accent);
  outline-offset: -1px;
}
.lead {
  position: relative;
  flex: none;
  width: var(--grip-w);
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--muted);
}
/* 把手只在需要時出現，覆蓋狀態標記，不推擠文字。 */
.grip {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--muted);
  background: var(--bar);
  opacity: 0;
  cursor: grab;
  touch-action: none;
  user-select: none;
}
.row:hover .grip,
.row:focus-within .grip,
.row.dragged .grip {
  opacity: 1;
}
.row:hover .grip {
  background: var(--hover);
}
.row.act:hover .grip,
.row.act:focus-within .grip {
  background: var(--selected);
}
.grip:disabled {
  opacity: 0;
  cursor: default;
}
.bm {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  color: var(--text-off);
}
.bm.run {
  color: var(--text);
}
.bm.act {
  color: var(--text-strong);
}
/* 別名最多 3 字，摺疊寬 64px 扣除左欄後放得下 3 個中文字。 */
.alias {
  padding: 0 4px;
  text-align: left;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  font-size: 13px;
  line-height: 18px;
}
.idx {
  font-size: 11px;
  line-height: 1;
  font-variant-numeric: tabular-nums;
  color: var(--muted);
}
.row.act .idx {
  color: var(--text-strong);
}
.live {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--running);
}
</style>
