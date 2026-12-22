import { describe, expect, it } from 'vitest'
import { shortLabels } from '../shortLabel'
import type { Profile } from '../../types'

/** 依序回傳每個名稱的標籤，有小字時寫成「小字/標籤」。 */
function labels(names: string[], profileNames: string[] = []) {
  const profiles: Profile[] = profileNames.map((name, i) => ({ id: i + 1, name }))
  const bookmarks = names.map((name, i) => ({ id: i + 1, name, url: '', profile_id: i + 1 }))
  const m = shortLabels(bookmarks, profiles)
  return bookmarks.map((b) => {
    const { tag, text } = m.get(b.id)!
    return tag ? `${tag}/${text}` : text
  })
}

describe('shortLabels', () => {
  it('括號內的帳號：gm、sm、pic、ap', () => {
    expect(labels(['Claude (gmail)', 'Claude (smail)', 'Claude (pic)', 'Claude (apple)'])).toEqual(['gm', 'sm', 'pic', 'ap'])
  })

  it('全形括號、方括號與 email 也能取', () => {
    expect(labels(['信箱（工作）', 'Mail [home]', 'Mail [bob@gmail.com]'])).toEqual(['信箱/工作', 'Ma/ho', 'Ma/bob'])
  })

  it('多種服務共用帳號時加服務小字', () => {
    expect(labels(['Claude (gmail)', 'Chatgpt (gmail)', 'Chatgpt (apple)', 'GitHub'])).toEqual(['Cl/gm', 'Ch/gm', 'Ch/ap', 'Gi'])
  })

  it('服務名稱前兩字相同時改用首尾字', () => {
    expect(labels(['Chrome (gmail)', 'Chat (gmail)'])).toEqual(['Ce/gm', 'Ct/gm'])
  })

  it('沒有括號取名稱尾段，數字尾段帶開頭字母', () => {
    expect(labels(['Google Drive', 'work-mail', 'Claude 2', '郵件', 'github'])).toEqual(['Dr', 'ma', 'C2', '郵件', 'gi'])
  })

  it('同名時改用 profile 名稱', () => {
    expect(labels(['Claude', 'Claude', 'Claude', 'Claude'], ['gmail', 'smail', 'pic', 'apple'])).toEqual(['gm', 'sm', 'pic', 'ap'])
  })

  it('前兩字撞名時加長', () => {
    expect(labels(['A (work)', 'A (woman)'])).toEqual(['wor', 'wom'])
  })

  it('前三字也撞名時用首尾字', () => {
    expect(labels(['A (smail)', 'A (smart)'])).toEqual(['sl', 'st'])
  })

  it('完全同名時編序號，每個都不同', () => {
    expect(labels(['A (gmail)', 'A (gmail)'])).toEqual(['gm1', 'gm2'])
    const many = labels(Array(12).fill('A (gmail)'))
    expect(new Set(many).size).toBe(12)
    expect(many.every((l) => l.length <= 3)).toBe(true)
  })

  it('寬字元最多兩個，空名稱與空括號不會壞', () => {
    expect(labels(['工作信箱', '', 'Mail ()'])).toEqual(['工作', '?', '()'])
  })
})
