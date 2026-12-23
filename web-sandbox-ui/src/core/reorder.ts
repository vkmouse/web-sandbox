/** 把 `id` 移到第 `to` 個位置（0 起算，超出範圍就停在頭尾），回傳新陣列。 */
export function moveTo(ids: number[], id: number, to: number): number[] {
  if (!ids.includes(id)) return [...ids]
  const next = ids.filter((other) => other !== id)
  next.splice(Math.max(0, Math.min(to, next.length)), 0, id)
  return next
}
