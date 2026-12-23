export interface Profile {
  id: number
  name: string
}

export interface Bookmark {
  id: number
  name: string
  url: string
  profile_id: number
  alias: string
}

export interface PaneInfo {
  index: number
  bookmark_id: number | null
  x: number
  y: number
  w: number
  h: number
  url: string
}

export interface Layout {
  count: number
  focus: number
  width: number
  height: number
  bar_w: number
  bar_expanded?: boolean
  fullscreen?: boolean
  url_h: number
  title_h: number
  maximized?: boolean
  panes: PaneInfo[]
}

export type Pending = { what: 'delete_bookmark'; id: number } | { what: 'delete_profile'; id: number }

export type ManageTab = 'bookmarks' | 'profiles'

/** 設定面板右側正在看哪一項：沒有、新增草稿（bookmark 會帶預設的 profile），或已存在的項目（依目前分類是 bookmark 或 profile）。 */
export type Selected = { kind: 'none' } | { kind: 'new'; profile_id: number | null } | { kind: 'item'; id: number }

export interface Confirm {
  title: string
  message: string
  pending: Pending
}

/** 設定面板（唯一的彈出層）。確認框疊在面板上，所以選取狀態不會因為按取消而遺失。 */
export interface Overlay {
  tab: ManageTab
  selected: Selected
  error: string | null
  confirm: Confirm | null
  /** 匯出／匯入的進度或結果。 */
  notice?: string | null
  /** 匯出／匯入進行中。 */
  busy?: boolean
}

/** Rust 推回來的完整狀態：前端只負責畫，不自己決定任何資料。 */
export interface Snapshot {
  profiles: Profile[]
  bookmarks: Bookmark[]
  layout: Layout
  /** 已經建立頁面（運行中）的 bookmark id，含在背景的。 */
  loaded: number[]
  overlay: Overlay | null
}
