// The places offered to a dragged window: columns, each with a width and split in rows.
export interface Column { w: number; rows: number }
export type Zone = readonly [x: number, y: number, w: number, h: number]
export interface Snap { id: string; zones: Zone[] }

/** The narrowest column, in parts of 24. */
export const LEAST = 3

export function zones(columns: Column[]): Zone[] {
  let x = 0
  return columns.flatMap(({ w, rows }) => {
    const left = x
    x += w
    return Array.from({ length: rows }, (_, row): Zone => [left, (row * 24) / rows, w, 24 / rows])
  })
}
/** The name of one made by the user: `7:1,10:2,7:1`. */
export const written = (columns: Column[]) => columns.map((c) => `${c.w}:${c.rows}`).join()
export const read = (id: string): Column[] => id.split(',').map((c) => { const [w, rows] = c.split(':').map(Number); return { w, rows } })
/** `count` columns, all the same or nearly. */
export const even = (count: number): Column[] => Array.from({ length: count }, (_, i) => ({ w: Math.floor((24 * (i + 1)) / count) - Math.floor((24 * i) / count), rows: 1 }))
/** The line on the right of a column goes to `x`: only the two columns beside it change. */
export function cut(columns: Column[], at: number, x: number): Column[] {
  const left = columns.slice(0, at).reduce((sum, c) => sum + c.w, 0)
  const both = columns[at].w + columns[at + 1].w
  const w = Math.max(LEAST, Math.min(both - LEAST, Math.round(x) - left))
  return columns.map((c, i) => (i === at ? { ...c, w } : i === at + 1 ? { ...c, w: both - w } : c))
}
