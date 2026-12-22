<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { Bridge } from '../core/bridge'
import { useSnapshot } from '../composables/useSnapshot'

const { snap } = useSnapshot()
const ov = computed(() => snap.value?.overlay ?? null)

const form = computed(() => (ov.value?.kind === 'bookmark_form' ? ov.value : null))
const menu = computed(() => (ov.value?.kind === 'menu' ? ov.value : null))
const confirm = computed(() => (ov.value?.kind === 'confirm' ? ov.value : null))
const profiles = computed(() => (ov.value?.kind === 'profiles' ? ov.value : null))

// 表單的草稿：Rust 驗證失敗時會把同樣的值連同錯誤訊息推回來，所以不會被清掉。
const name = ref('')
const url = ref('')
const profileId = ref<number | null>(null)
const newProfile = ref('')

watch(
  form,
  (f) => {
    if (f) {
      name.value = f.name
      url.value = f.url
      profileId.value = f.profile_id
    }
  },
  { immediate: true },
)

const menuPos = computed(() => {
  const m = menu.value
  if (!m) return {}
  return { left: Math.min(m.x, window.innerWidth - 168) + 'px', top: Math.min(m.y, window.innerHeight - 76) + 'px' }
})

const countOf = (pid: number) => snap.value?.bookmarks.filter((b) => b.profile_id === pid).length ?? 0

function save() {
  Bridge.send('save_bookmark', { id: form.value?.id ?? null, name: name.value, url: url.value, profile_id: profileId.value })
}
function addProfile() {
  Bridge.send('add_profile', { name: newProfile.value })
  newProfile.value = ''
}
function close() {
  Bridge.send('close_overlay')
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') close()
}
onMounted(() => window.addEventListener('keydown', onKey))
onUnmounted(() => window.removeEventListener('keydown', onKey))
</script>

<template>
  <!-- 整個視窗大的透明層：選單不遮暗，對話框遮暗；點空白處關閉 -->
  <div v-if="ov" class="backdrop" :class="{ dim: !menu }" @mousedown.self="close" @contextmenu.prevent>
    <div v-if="menu" class="menu" :style="menuPos">
      <button @click="Bridge.send('open_edit_bookmark', { id: menu.bookmark_id })">編輯</button>
      <button class="danger" @click="Bridge.send('ask_delete_bookmark', { id: menu.bookmark_id })">刪除</button>
    </div>

    <div v-else-if="form" class="dialog">
      <h2>{{ form.id === null ? '新增 bookmark' : '編輯 bookmark' }}</h2>
      <label>名稱<input v-model="name" autofocus @keydown.enter="save" /></label>
      <label>網址<input v-model="url" placeholder="https://" @keydown.enter="save" /></label>
      <label>
        所屬 profile
        <select v-model="profileId">
          <option :value="null" disabled>請選擇</option>
          <option v-for="p in snap?.profiles" :key="p.id" :value="p.id">{{ p.name }}</option>
        </select>
      </label>
      <p v-if="form.error" class="err">{{ form.error }}</p>
      <div class="row">
        <button @click="close">取消</button>
        <button class="primary" @click="save">儲存</button>
      </div>
    </div>

    <div v-else-if="confirm" class="dialog">
      <h2>{{ confirm.title }}</h2>
      <p>{{ confirm.message }}</p>
      <div class="row">
        <button @click="close">取消</button>
        <button class="danger-fill" @click="Bridge.send('confirm')">確認刪除</button>
      </div>
    </div>

    <div v-else-if="profiles" class="dialog">
      <h2>Profiles</h2>
      <ul>
        <li v-for="p in snap?.profiles" :key="p.id">
          <span>{{ p.name }}</span>
          <small>{{ countOf(p.id) }} 個 bookmark</small>
          <button class="danger" @click="Bridge.send('ask_delete_profile', { id: p.id })">刪除</button>
        </li>
      </ul>
      <div class="add">
        <input v-model="newProfile" placeholder="新 profile 名稱" @keydown.enter="addProfile" />
        <button class="primary" @click="addProfile">新增</button>
      </div>
      <p v-if="profiles.error" class="err">{{ profiles.error }}</p>
      <div class="row"><button @click="close">關閉</button></div>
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
}
.backdrop.dim {
  background: rgba(0, 0, 0, 0.45);
}
.menu {
  position: absolute;
  width: 160px;
  background: var(--panel);
  border: 1px solid #454545;
  border-radius: 4px;
  padding: 4px 0;
  box-shadow: 0 4px 14px rgba(0, 0, 0, 0.5);
}
.menu button {
  display: block;
  width: 100%;
  text-align: left;
  padding: 5px 14px;
  background: none;
  border: 0;
  color: var(--text);
  cursor: pointer;
}
.menu button:hover {
  background: var(--accent);
  color: #fff;
}
.menu button.danger {
  color: var(--error);
}
.dialog {
  width: 380px;
  background: var(--panel);
  border: 1px solid #454545;
  border-radius: 6px;
  padding: 16px 18px;
  box-shadow: 0 8px 30px rgba(0, 0, 0, 0.6);
}
h2 {
  margin: 0 0 12px;
  font-size: 15px;
  font-weight: 500;
  color: #fff;
}
label {
  display: block;
  margin-bottom: 10px;
  color: var(--muted);
  font-size: 12px;
}
input,
select {
  display: block;
  width: 100%;
  margin-top: 3px;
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
}
.err {
  margin: 0 0 8px;
  color: var(--error);
}
.row {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 12px;
}
.row button,
.add button {
  padding: 4px 14px;
  background: #3a3a3a;
  border: 0;
  border-radius: 3px;
  color: #fff;
  cursor: pointer;
}
button.primary {
  background: var(--accent) !important;
}
button.danger-fill {
  background: var(--danger) !important;
}
ul {
  list-style: none;
  margin: 0 0 10px;
  padding: 0;
}
li {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 5px 0;
  border-bottom: 1px solid var(--line);
}
li span {
  flex: 1;
  color: #fff;
}
li small {
  color: var(--muted);
}
li button {
  background: none;
  border: 0;
  cursor: pointer;
}
li button.danger {
  color: var(--error);
}
.add {
  display: flex;
  gap: 8px;
}
.add input {
  margin: 0;
}
</style>
