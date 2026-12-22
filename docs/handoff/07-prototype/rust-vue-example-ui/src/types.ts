export interface Profile {
  id: number
  name: string
}

export interface Bookmark {
  id: number
  name: string
  url: string
  profile_id: number
}

export interface PaneInfo {
  index: number
  profile_id: number | null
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
  status_h: number
  url_h: number
  panes: PaneInfo[]
}

export type Pending = { what: 'delete_bookmark'; id: number } | { what: 'delete_profile'; id: number }

export type Overlay =
  | { kind: 'bookmark_form'; id: number | null; name: string; url: string; profile_id: number | null; error: string | null }
  | { kind: 'menu'; bookmark_id: number; x: number; y: number }
  | { kind: 'confirm'; title: string; message: string; pending: Pending }
  | { kind: 'profiles'; error: string | null }

/** Rust 推回來的完整狀態：前端只負責畫，不自己決定任何資料。 */
export interface Snapshot {
  profiles: Profile[]
  bookmarks: Bookmark[]
  layout: Layout
  overlay: Overlay | null
}
