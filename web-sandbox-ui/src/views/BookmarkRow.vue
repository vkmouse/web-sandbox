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
  <div class="row" :class="{ open: expanded, act: active, dragged }" :data-id="id">
    <button
      v-if="expanded"
      class="grip"
      :disabled="disabled"
      title="拖曳排序（Alt+↑/↓ 移動）"
      :aria-label="`排序 ${label}：拖曳，或按 Alt+上下鍵`"
      @pointerdown="$emit('drag', $event)"
      @contextmenu.prevent
    >
      <svg viewBox="0 0 8 14" width="8" height="14" fill="currentColor" aria-hidden="true">
        <path d="M0 1h3v3H0zM5 1h3v3H5zM0 5.5h3v3H0zM5 5.5h3v3H5zM0 10h3v3H0zM5 10h3v3H5z" />
      </svg>
    </button>
    <button class="bm" :class="{ run: running, act: active }" :title="title" @click="$emit('open')" @contextmenu.prevent="$emit('close')">
      <span class="alias">{{ label }}</span>
      <span class="mark">
        <span v-if="pane !== null" class="idx">{{ pane }}</span>
        <span v-else-if="background" class="live"></span>
      </span>
    </button>
  </div>
</template>

<style scoped>
/* 列本身負責底色與選取線，把手與按鈕都在列內。 */
.row {
  display: flex;
  flex: none;
  align-self: stretch;
  height: var(--row-collapsed);
  border-left: 2px solid transparent;
}
.row.open {
  height: var(--row-open);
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
/* 把手只在需要時出現；保留寬度，出現時文字不位移。 */
.grip {
  flex: none;
  width: var(--grip-w);
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--text);
  opacity: 0;
  cursor: grab;
  touch-action: none;
  user-select: none;
}
.row:hover .grip,
.row:focus-within .grip,
.row.act .grip,
.row.dragged .grip {
  opacity: 1;
}
.grip:disabled {
  opacity: 0;
  cursor: default;
}
/* 摺疊：別名在上、狀態在下，兩者各有固定空間，不會互相覆蓋。 */
.bm {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  color: var(--text-off);
}
.bm.run {
  color: var(--text);
}
.bm.act {
  color: var(--text-strong);
}
/* 48px 寬、10px 字、3 行，可放下 8 個中日韓字。 */
.alias {
  flex: 1;
  min-height: 0;
  width: 100%;
  padding: 0 4px;
  display: flex;
  align-items: center;
  justify-content: center;
  text-align: center;
  overflow: hidden;
  overflow-wrap: anywhere;
  font-size: 10px;
  line-height: 11px;
}
.mark {
  flex: none;
  height: 12px;
  display: flex;
  align-items: center;
  justify-content: center;
}
/* 展開：單行，狀態固定在右側欄位。 */
.open .bm {
  flex-direction: row;
  align-items: center;
}
.open .alias {
  display: block;
  padding: 0 4px;
  text-align: left;
  white-space: nowrap;
  text-overflow: ellipsis;
  font-size: 13px;
  line-height: 18px;
}
.open .mark {
  width: var(--mark-w);
  height: 100%;
}
.idx {
  min-width: 12px;
  height: 12px;
  padding: 0 2px;
  border: 1px solid currentColor;
  border-radius: 2px;
  font-size: 9px;
  line-height: 10px;
  text-align: center;
}
.live {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--running);
}
</style>
