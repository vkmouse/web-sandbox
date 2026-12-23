<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { Bridge } from '../core/bridge'
import { useSnapshot } from '../composables/useSnapshot'
import type { ManageTab, Selected } from '../types'

const { snap } = useSnapshot()

// 設定面板（唯一的彈出層）：分類、選取項目、錯誤訊息、刪除確認框，全部由 Rust 決定；
// 這裡只多存「輸入中的草稿」與搜尋字，它們不屬於任何要存檔的資料。
const ov = computed(() => snap.value?.overlay ?? null)
const tab = computed<ManageTab>(() => ov.value?.tab ?? 'bookmarks')
const selected = computed<Selected>(() => ov.value?.selected ?? { kind: 'none' })

const bookmarks = computed(() => snap.value?.bookmarks ?? [])
const profiles = computed(() => snap.value?.profiles ?? [])
const profileName = (id: number) => profiles.value.find((p) => p.id === id)?.name ?? ''
const bookmarksOf = (pid: number) => bookmarks.value.filter((b) => b.profile_id === pid)

const cats = computed(() => [
  { tab: 'bookmarks' as const, label: 'Bookmarks', count: bookmarks.value.length },
  { tab: 'profiles' as const, label: 'Profiles', count: profiles.value.length },
])

// ---------- 清單 ----------

const query = ref('')
const q = computed(() => query.value.trim().toLowerCase())
const hit = (...texts: string[]) => !q.value || texts.some((t) => t.toLowerCase().includes(q.value))
const listBookmarks = computed(() => bookmarks.value.filter((b) => hit(b.name, b.url, profileName(b.profile_id))))
const listProfiles = computed(() => profiles.value.filter((p) => hit(p.name)))
const noMatch = computed(() => (tab.value === 'bookmarks' ? !listBookmarks.value.length : !listProfiles.value.length) && selected.value.kind !== 'new')
watch(tab, () => (query.value = ''))

const selId = computed(() => (selected.value.kind === 'item' ? selected.value.id : null))
const isNew = computed(() => selected.value.kind === 'new')
const curBookmark = computed(() => (tab.value === 'bookmarks' && selId.value !== null ? (bookmarks.value.find((b) => b.id === selId.value) ?? null) : null))
const curProfile = computed(() => (tab.value === 'profiles' && selId.value !== null ? (profiles.value.find((p) => p.id === selId.value) ?? null) : null))

// ---------- 草稿 ----------

const name = ref('')
const url = ref('')
const alias = ref('')
/** 與 Rust 的 `ALIAS_MAX_CHARS` 相同。用字元數驗證而不用 maxlength：maxlength 算 UTF-16，emoji 會算成 2。 */
const ALIAS_MAX = 8
const aliasTooLong = computed(() => tab.value === 'bookmarks' && [...alias.value.trim()].length > ALIAS_MAX)
const profileId = ref<number | null>(null)
const nameInput = ref<HTMLInputElement | null>(null)
/** 「放棄未儲存的修改？」確認框：有值時顯示，值是確認放棄後要執行的動作。 */
const discard = ref<(() => void) | null>(null)
const keepBtn = ref<HTMLButtonElement | null>(null)
watch(discard, (d) => d && nextTick(() => keepBtn.value?.focus()))

/** 把草稿重設成目前選到的項目（新增則是空白，bookmark 帶 Rust 給的預設 profile）。 */
function resetDraft() {
  const s = selected.value
  if (tab.value === 'bookmarks') {
    const b = curBookmark.value
    name.value = b?.name ?? ''
    url.value = b?.url ?? ''
    alias.value = b?.alias ?? ''
    profileId.value = b ? b.profile_id : s.kind === 'new' ? s.profile_id : null
  } else {
    name.value = curProfile.value?.name ?? ''
    url.value = ''
    alias.value = ''
    profileId.value = null
  }
  if (s.kind === 'new') nextTick(() => nameInput.value?.focus())
}

// 面板開啟、換分類、換項目、或項目存檔後的內容變了，才重設草稿；
// 驗證失敗時推回來的只有錯誤訊息，所以輸入中的內容會保留。
// 選取一換，等著確認的「放棄修改」也跟著作廢（它指的是舊的選取）。
const sourceKey = computed(() => JSON.stringify([ov.value !== null, tab.value, selected.value, curBookmark.value, curProfile.value]))
watch(
  sourceKey,
  () => {
    discard.value = null
    resetDraft()
  },
  { immediate: true },
)

/** 跟已存的內容比（前後空白不算），不一樣才算有未儲存的修改。 */
const dirty = computed(() => {
  const b = curBookmark.value
  if (b) return name.value.trim() !== b.name || url.value.trim() !== b.url || alias.value.trim() !== b.alias || profileId.value !== b.profile_id
  const p = curProfile.value
  return p ? name.value.trim() !== p.name : false
})
/** 有沒有離開就會遺失的輸入：既有項目看 dirty；新增草稿只要名稱或網址有打字就算。 */
const unsaved = computed(() => dirty.value || (isNew.value && (name.value.trim() !== '' || url.value.trim() !== '' || alias.value.trim() !== '')))

const heading = computed(() => {
  if (isNew.value) return tab.value === 'bookmarks' ? '新增 Bookmark' : '新增 Profile'
  return curBookmark.value?.name ?? curProfile.value?.name ?? ''
})
const draftLabel = computed(() => name.value.trim() || (tab.value === 'bookmarks' ? '未命名的 bookmark' : '未命名的 profile'))

// ---------- 指令（只送意圖，驗證與存檔都在 Rust） ----------

/** 輸入法組字中（含 WebKitGTK 只給 keyCode 229 的情況）：Enter 是選字、Esc 是取消組字，都不是給面板的指令。 */
const composing = (e: KeyboardEvent) => e.isComposing || e.keyCode === 229

/** 離開目前的輸入之前：有未儲存的內容就先問，確定放棄才執行；沒有就直接執行。匯出／匯入中 Rust 本來就不收指令，不攔。 */
function guard(action: () => void) {
  if (unsaved.value && !ov.value?.busy) discard.value = action
  else action()
}
function keepEditing() {
  discard.value = null
}
function discardAndGo() {
  const go = discard.value
  discard.value = null
  resetDraft()
  go?.()
}

function showTab(t: ManageTab) {
  guard(() => Bridge.send('open_manage', { tab: t }))
}
function select(id: number) {
  const cmd = tab.value === 'bookmarks' ? 'open_edit_bookmark' : 'open_edit_profile'
  // 點的就是目前這一項：選取不變，輸入也保留，不用問。
  if (id === selId.value) Bridge.send(cmd, { id })
  else guard(() => Bridge.send(cmd, { id }))
}
function newItem() {
  const cmd = tab.value === 'bookmarks' ? 'open_add_bookmark' : 'open_add_profile'
  // 已經在新增草稿上：草稿不會被換掉，不用問。
  if (isNew.value) Bridge.send(cmd)
  else guard(() => Bridge.send(cmd))
}
function save() {
  if (aliasTooLong.value) return
  if (tab.value === 'bookmarks') {
    Bridge.send('save_bookmark', { id: curBookmark.value?.id ?? null, name: name.value, url: url.value, profile_id: profileId.value, alias: alias.value })
  } else if (curProfile.value) {
    Bridge.send('rename_profile', { id: curProfile.value.id, name: name.value })
  } else {
    Bridge.send('add_profile', { name: name.value })
  }
}
/** Enter：新增隨時可送；既有項目要有修改才送。 */
function submit() {
  if (isNew.value || dirty.value) save()
}
/** 新增草稿的「取消」：回到這個分類的預設選取。 */
function cancelNew() {
  Bridge.send('open_manage', { tab: tab.value })
}
function askDelete(id: number) {
  Bridge.send(tab.value === 'bookmarks' ? 'ask_delete_bookmark' : 'ask_delete_profile', { id })
}
function exportProfile(id: number) {
  Bridge.send('export_profile', { id })
}
function importProfile() {
  Bridge.send('import_profile')
}
/** 匯出／匯入進行中的「取消」：由 Rust 中止作業並把結果寫進 notice。 */
function cancelTransfer() {
  Bridge.send('cancel_transfer')
}
/**
 * Esc／點空白處／✕：Rust 的刪除確認框開著時，只會關掉它（輸入不受影響）；
 * 否則是關面板，有未儲存的輸入會先問過。
 * 匯出／匯入進行中：Rust 把關閉面板視同取消作業，所以這時直接送出、不問放棄修改（見 guard）。
 */
function close() {
  if (ov.value?.confirm) Bridge.send('close_overlay')
  else guard(() => Bridge.send('close_overlay'))
}

function onKey(e: KeyboardEvent) {
  if (e.key !== 'Escape' || composing(e)) return
  // 「放棄修改？」開著時，Esc 就是「繼續編輯」。
  if (discard.value) keepEditing()
  else close()
}
/** 名稱／網址欄的 Enter：組字中是選字，「放棄修改？」開著時也不能偷偷存檔。 */
function onEnter(e: KeyboardEvent) {
  if (composing(e) || discard.value) return
  submit()
}
onMounted(() => window.addEventListener('keydown', onKey))
onUnmounted(() => window.removeEventListener('keydown', onKey))
</script>

<template>
  <!-- 整個視窗大的透明層，面板外遮暗；點空白處等同取消 -->
  <div v-if="ov" class="backdrop" @mousedown.self="close" @contextmenu.prevent>
    <div class="dialog panel" role="dialog" aria-label="設定">
      <header class="titlebar">
        <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <circle cx="12" cy="12" r="3" />
          <path
            d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"
          />
        </svg>
        <span class="title">設定</span>
        <button class="x" title="關閉 (Esc)" aria-label="關閉" @click="close">✕</button>
      </header>

      <div class="body">
        <nav class="cats">
          <button v-for="c in cats" :key="c.tab" :class="{ on: tab === c.tab }" @click="showTab(c.tab)">
            <span>{{ c.label }}</span>
            <small class="count">{{ c.count }}</small>
          </button>
        </nav>

        <section class="list-col">
          <div class="list-head">
            <input v-model="query" class="search" type="search" placeholder="搜尋…" />
            <button class="primary new" @click="newItem">{{ tab === 'bookmarks' ? '新增 Bookmark' : '新增 Profile' }}</button>
            <button v-if="tab === 'profiles'" class="secondary import" @click="importProfile">匯入 Profile…</button>
          </div>
          <ul class="items">
            <li v-if="isNew" class="row sel draft">
              <div class="main">
                <span class="name">{{ draftLabel }}</span>
              </div>
              <span class="dot" title="尚未儲存">●</span>
            </li>
            <template v-if="tab === 'bookmarks'">
              <li v-for="b in listBookmarks" :key="b.id" class="row" :class="{ sel: b.id === selId }" @click="select(b.id)">
                <div class="main">
                  <span class="name">{{ b.name }}</span>
                  <small class="sub">{{ profileName(b.profile_id) }} · {{ b.url }}</small>
                </div>
                <span v-if="b.id === selId && dirty" class="dot" title="尚未儲存">●</span>
                <button class="trash" title="刪除" aria-label="刪除" @click.stop="askDelete(b.id)">
                  <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <path d="M3 6h18M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2m3 0-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
                  </svg>
                </button>
              </li>
            </template>
            <template v-else>
              <li v-for="p in listProfiles" :key="p.id" class="row" :class="{ sel: p.id === selId }" @click="select(p.id)">
                <div class="main">
                  <span class="name">{{ p.name }}</span>
                  <small class="sub">{{ bookmarksOf(p.id).length }} 個 bookmark</small>
                </div>
                <span v-if="p.id === selId && dirty" class="dot" title="尚未儲存">●</span>
                <button class="trash" title="刪除" aria-label="刪除" @click.stop="askDelete(p.id)">
                  <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <path d="M3 6h18M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2m3 0-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
                  </svg>
                </button>
              </li>
            </template>
            <li v-if="noMatch" class="none">{{ q ? '沒有符合的項目' : tab === 'bookmarks' ? '還沒有 bookmark' : '還沒有 profile' }}</li>
          </ul>
        </section>

        <section class="detail">
          <div v-if="selected.kind === 'none'" class="empty">
            <strong>{{ tab === 'bookmarks' ? '還沒有 bookmark' : '還沒有 profile' }}</strong>
            <span>{{ tab === 'bookmarks' ? '按左邊的「新增 Bookmark」建立第一個。' : '按左邊的「新增 Profile」建立第一個。' }}</span>
          </div>

          <template v-else>
            <h1>{{ heading }}</h1>
            <p v-if="curBookmark" class="tag">{{ profileName(curBookmark.profile_id) }}</p>

            <label class="field">
              <span class="lbl">名稱</span>
              <input ref="nameInput" v-model="name" class="f-name" @keydown.enter="onEnter" />
            </label>

            <template v-if="tab === 'bookmarks'">
              <label class="field">
                <span class="lbl">別名</span>
                <span class="hint">選填，最多 {{ ALIAS_MAX }} 字</span>
                <input v-model="alias" class="f-alias" :aria-invalid="aliasTooLong" @keydown.enter="onEnter" />
                <span v-if="aliasTooLong" class="err alias-err" role="alert">別名最長 {{ ALIAS_MAX }} 字</span>
              </label>
              <label class="field">
                <span class="lbl">網址</span>
                <span class="hint">需以 http:// 或 https:// 開頭</span>
                <input v-model="url" class="f-url" placeholder="https://" @keydown.enter="onEnter" />
              </label>
              <label class="field">
                <span class="lbl">所屬 Profile</span>
                <span class="hint">更換 profile 後頁面會重新載入</span>
                <select v-model="profileId" class="f-profile">
                  <option :value="null" disabled>請選擇</option>
                  <option v-for="p in profiles" :key="p.id" :value="p.id">{{ p.name }}</option>
                </select>
              </label>
            </template>

            <template v-else>
              <p class="hint note">各 profile 的 cookie 和登入狀態分開。刪除 profile 時，底下的 bookmark 也會刪除。</p>
              <div v-if="curProfile" class="contents">
                <span class="lbl">使用這個 Profile 的 Bookmark（{{ bookmarksOf(curProfile.id).length }}）</span>
                <p v-if="!bookmarksOf(curProfile.id).length" class="hint">還沒有 bookmark 使用這個 profile。</p>
                <ul v-else class="uses">
                  <li v-for="b in bookmarksOf(curProfile.id)" :key="b.id">
                    <span>{{ b.name }}</span>
                    <small>{{ b.url }}</small>
                  </li>
                </ul>
              </div>
            </template>

            <p v-if="ov.error" class="err">{{ ov.error }}</p>
            <p v-if="ov.notice" class="notice" role="status">{{ ov.notice }}</p>

            <div class="actions">
              <template v-if="isNew">
                <button class="cancel" @click="cancelNew">取消</button>
                <button class="primary create" :disabled="aliasTooLong" @click="save">建立</button>
              </template>
              <template v-else>
                <button class="primary save" :disabled="!dirty || aliasTooLong" @click="save">儲存</button>
                <button class="revert" :disabled="!dirty" @click="resetDraft">還原</button>
                <button v-if="curProfile" class="export" @click="exportProfile(curProfile.id)">匯出…</button>
                <button v-if="selId !== null" class="danger-btn remove" @click="askDelete(selId)">刪除</button>
              </template>
            </div>
          </template>
        </section>
      </div>

      <!-- 匯出／匯入中：蓋住面板，避免中途操作；唯一能按的是「取消」 -->
      <div v-if="ov.busy" class="confirm-backdrop busy">
        <div class="confirm">
          <p role="status">{{ ov.notice }}</p>
          <div class="row-btns">
            <button class="cancel-transfer" @click="cancelTransfer">取消</button>
          </div>
        </div>
      </div>

      <!-- 刪除確認框：疊在面板上，取消只會關掉它，面板的選取不變 -->
      <div v-if="ov.confirm" class="confirm-backdrop" @mousedown.self="close">
        <div class="confirm">
          <h2>{{ ov.confirm.title }}</h2>
          <p>{{ ov.confirm.message }}</p>
          <div class="row-btns">
            <button @click="close">取消</button>
            <button class="danger-fill" @click="Bridge.send('confirm')">確認刪除</button>
          </div>
        </div>
      </div>

      <!-- 放棄修改確認框：輸入還沒存就要離開時才出現，只存在前端；Esc／點暗處＝繼續編輯 -->
      <div v-if="discard" class="confirm-backdrop discard" @mousedown.self="keepEditing">
        <div class="confirm" role="alertdialog" aria-modal="true" aria-label="放棄修改">
          <h2>放棄未儲存的修改？</h2>
          <p>這裡的輸入還沒有儲存，離開後會遺失。</p>
          <div class="row-btns">
            <button ref="keepBtn" class="keep" @click="keepEditing">繼續編輯</button>
            <button class="danger-fill drop" @click="discardAndGo">放棄修改</button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.backdrop {
  position: fixed;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.45);
}
.dialog {
  position: relative;
  display: flex;
  flex-direction: column;
  width: min(940px, calc(100vw - 48px));
  height: min(580px, calc(100vh - 48px));
  overflow: hidden;
  background: var(--bg);
  border: 1px solid #454545;
  border-radius: 6px;
  box-shadow: 0 8px 30px rgba(0, 0, 0, 0.6);
}

/* 標題列 */
.titlebar {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 34px;
  flex: none;
  padding: 0 6px 0 12px;
  background: var(--panel);
  border-bottom: 1px solid var(--line);
  color: #fff;
}
.title {
  font-weight: 600;
}
.x {
  margin-left: auto;
  width: 26px;
  height: 24px;
  background: none;
  border: 0;
  border-radius: 3px;
  color: var(--muted);
  cursor: pointer;
}
.x:hover {
  background: var(--hover);
  color: #fff;
}

.body {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 150px 270px 1fr;
}

/* 左：分類 */
.cats {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 8px 6px;
  background: var(--panel);
  border-right: 1px solid var(--line);
}
.cats button {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 10px;
  background: none;
  border: 0;
  border-radius: 4px;
  color: var(--text);
  text-align: left;
  cursor: pointer;
}
.cats button:hover {
  background: var(--hover);
}
.cats button.on {
  background: #37373d;
  color: #fff;
}
.count {
  color: var(--muted);
  font-size: 11px;
}

/* 中：搜尋、新增、清單 */
.list-col {
  display: flex;
  flex-direction: column;
  min-height: 0;
  border-right: 1px solid var(--line);
}
.list-head {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px;
}
input,
select {
  display: block;
  width: 100%;
  padding: 5px 8px;
  background: var(--input);
  border: 1px solid #555;
  border-radius: 3px;
  color: #fff;
  font: inherit;
}
input:focus,
select:focus {
  outline: 1px solid var(--accent);
  border-color: var(--accent);
}
button.primary {
  height: 26px;
  padding: 0 14px;
  background: var(--accent);
  border: 0;
  border-radius: 2px;
  color: #fff;
  cursor: pointer;
}
button.primary:hover:not(:disabled) {
  filter: brightness(1.15);
}
button:disabled {
  opacity: 0.45;
  cursor: default;
}
.items {
  flex: 1;
  min-height: 0;
  margin: 0;
  padding: 0;
  list-style: none;
  overflow-y: auto;
}
.row {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 8px 6px 12px;
  cursor: pointer;
}
.row:hover {
  background: var(--hover);
}
.row.sel {
  background: var(--sel);
}
.row.draft {
  cursor: default;
  font-style: italic;
}
.main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}
.name {
  overflow: hidden;
  color: #fff;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.sub {
  overflow: hidden;
  color: var(--muted);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.dot {
  color: #ccc;
  font-size: 9px;
}
.trash {
  display: none;
  width: 22px;
  height: 22px;
  align-items: center;
  justify-content: center;
  background: none;
  border: 0;
  border-radius: 3px;
  color: var(--text);
  cursor: pointer;
}
.row:hover .trash,
.row.sel .trash {
  display: flex;
}
.trash:hover {
  background: rgba(255, 255, 255, 0.12);
  color: #fff;
}
.none {
  padding: 14px 12px;
  color: var(--muted);
  text-align: center;
}

/* 右：詳細資料 */
.detail {
  min-width: 0;
  padding: 18px 26px;
  overflow-y: auto;
}
h1 {
  margin: 0 0 2px;
  font-size: 22px;
  font-weight: 500;
  color: #fff;
}
.tag {
  margin: 0 0 14px;
  color: var(--muted);
  font-style: italic;
}
.field {
  display: block;
  max-width: 480px;
  margin: 14px 0 0;
}
.lbl {
  display: block;
  margin-bottom: 3px;
  color: #fff;
  font-weight: 600;
}
.hint {
  display: block;
  margin-bottom: 4px;
  color: var(--muted);
}
.note {
  max-width: 480px;
  margin: 14px 0 0;
}
.field input,
.field select {
  margin-top: 2px;
}
.contents {
  max-width: 480px;
  margin-top: 16px;
}
.uses {
  margin: 4px 0 0;
  padding: 0;
  list-style: none;
  border-top: 1px solid var(--line);
}
.uses li {
  display: flex;
  gap: 12px;
  padding: 5px 2px;
  border-bottom: 1px solid var(--line);
}
.uses li span {
  min-width: 90px;
  color: #fff;
}
.uses li small {
  overflow: hidden;
  color: var(--muted);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.err {
  max-width: 480px;
  margin: 14px 0 0;
  color: var(--error);
}
.actions {
  display: flex;
  align-items: center;
  gap: 8px;
  max-width: 480px;
  margin-top: 20px;
}
.actions button:not(.primary),
.row-btns button {
  height: 26px;
  padding: 0 14px;
  background: #3a3a3a;
  border: 0;
  border-radius: 2px;
  color: #fff;
  cursor: pointer;
}
.actions .danger-btn {
  margin-left: auto;
  background: none;
  border: 1px solid var(--danger);
  color: var(--error);
}
.actions .danger-btn:hover {
  background: var(--danger);
  color: #fff;
}
.notice {
  max-width: 480px;
  margin: 14px 0 0;
  color: var(--muted);
  overflow-wrap: anywhere;
}
button.secondary {
  height: 26px;
  background: #3a3a3a;
  border: 0;
  border-radius: 2px;
  color: #fff;
  cursor: pointer;
}
.empty {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  color: var(--muted);
}
.empty strong {
  color: #fff;
}

/* 刪除確認框 */
.confirm-backdrop {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.5);
}
.confirm {
  width: 380px;
  padding: 16px 18px;
  background: var(--panel);
  border: 1px solid #454545;
  border-radius: 6px;
  box-shadow: 0 8px 30px rgba(0, 0, 0, 0.6);
}
.confirm h2 {
  margin: 0 0 10px;
  font-size: 15px;
  font-weight: 500;
  color: #fff;
}
.confirm p {
  margin: 0;
}
.row-btns {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 16px;
}
button.danger-fill {
  background: var(--danger) !important;
}
</style>
