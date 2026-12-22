// 折疊側邊欄的短標籤：只由 bookmark 與 profile 名稱推導，不存檔。
import type { Bookmark, Profile } from '../types'

export interface ShortLabel {
  /** 服務名稱的小字；只有需要區分多種服務時才有。 */
  tag: string
  text: string
}

const WIDE = /[\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\uff00-\uff60\p{Extended_Pictographic}]/u

/** 取前幾個字元；中日韓與 emoji 較寬，另以寬度上限擋住，避免超出圖示。 */
function cut(s: string, count: number): string {
  let out = ''
  let width = 0
  for (const c of Array.from(s).slice(0, count)) {
    width += WIDE.test(c) ? 1.5 : 1
    if (width > 3) break
    out += c
  }
  return out
}

const abbreviate = (s: string) => (Array.from(s).length <= 3 ? cut(s, 3) : cut(s, 2))

const firstAndLast = (s: string) => {
  const c = Array.from(s)
  return c.length > 1 ? c[0]! + c[c.length - 1]! : s
}

/** 最後一組括號（半形、全形、方括號）裡的字是帳號，其餘是服務名稱。 */
function split(name: string): { main: string; hint: string } {
  const found = [...name.matchAll(/[(（[【]([^()（）[\]【】]*)[)）\]】]/g)].filter((m) => m[1]!.trim() !== '').pop()
  if (!found) return { main: name.trim(), hint: '' }
  const main = (name.slice(0, found.index) + name.slice(found.index + found[0].length)).trim()
  // email 只取 @ 前面，否則同一家信箱的帳號全部一樣。
  const inner = found[1]!.trim()
  return { main, hint: inner.split('@')[0] || inner }
}

/** 名稱的最後一段；純數字的尾段加上開頭字母（Claude 2 → C2）。 */
function tail(name: string): string {
  const words = name.split(/[\s\-_|·:/]+/).filter(Boolean)
  const last = words[words.length - 1] ?? name
  return words.length > 1 && /^\d{1,2}$/.test(last) ? Array.from(words[0]!)[0]! + last : last
}

export function shortLabels(bookmarks: Bookmark[], profiles: Profile[]): Map<number, ShortLabel> {
  const key = (s: string) => s.toLowerCase()
  const names = bookmarks.map((b) => key(b.name.trim()))

  const items = bookmarks.map((b, i) => {
    const { main, hint } = split(b.name)
    if (hint) return { id: b.id, main, hint }
    // 同名的 bookmark 只能靠 profile 區分。
    const duplicated = names.indexOf(names[i]!) !== names.lastIndexOf(names[i]!)
    const profile = duplicated ? (profiles.find((p) => p.id === b.profile_id)?.name.trim() ?? '') : ''
    if (profile) return { id: b.id, main, hint: split(profile).hint || tail(profile) }
    return { id: b.id, main: '', hint: tail(main) || '?' }
  })

  const mains = [...new Map(items.filter((x) => x.main).map((x) => [key(x.main), x.main])).values()]
  const tagOf = (main: string) => {
    if (!main || mains.length < 2) return ''
    const clash = mains.some((m) => key(m) !== key(main) && key(cut(m, 2)) === key(cut(main, 2)))
    return clash ? cut(firstAndLast(main), 2) : cut(main, 2)
  }

  const result = new Map<number, ShortLabel>()
  const taken = new Set<string>()
  const keyOf = (l: ShortLabel) => key(`${l.tag}\n${l.text}`)
  let pending = items.map((x) => ({ ...x, tag: tagOf(x.main) }))

  // 撞名的整組一起換下一種寫法，結果不受 bookmark 順序影響。
  for (const make of [abbreviate, (s: string) => cut(s, 3), (s: string) => cut(firstAndLast(s), 2)]) {
    const tries = pending.map((x) => ({ x, label: { tag: x.tag, text: make(x.hint) } }))
    const count = new Map<string, number>()
    tries.forEach(({ label }) => count.set(keyOf(label), (count.get(keyOf(label)) ?? 0) + 1))
    pending = []
    for (const { x, label } of tries) {
      if (count.get(keyOf(label)) === 1 && !taken.has(keyOf(label))) result.set(x.id, label)
      else pending.push(x)
    }
    result.forEach((l) => taken.add(keyOf(l)))
  }

  // 名稱完全相同時只剩序號可用，依 bookmark 順序編。
  for (const x of pending) {
    let n = 1
    let label: ShortLabel
    do label = { tag: x.tag, text: cut(x.hint, n < 10 ? 2 : 1) + n++ }
    while (taken.has(keyOf(label)))
    result.set(x.id, label)
    taken.add(keyOf(label))
  }
  return result
}
