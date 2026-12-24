// Several items together: moving them, copying them, putting them in a folder.
import { tr } from '../tr'
import { toast } from '../link.svelte'
import { commit, grid, studio, take, type Btn, type RawGrid } from './store.svelte'

interface Spot { x: number; y: number }
const wide = (b: Btn) => b.w || 1
const high = (b: Btn) => b.h || 1

/** The selected items, copied. */
export const chosen = () => studio.picked.map((i) => grid()?.buttons[i]).filter((b): b is Btn => !!b).map((b) => $state.snapshot(b) as Btn)

function fits(g: RawGrid, x: number, y: number, b: Btn, others: Btn[]) {
  if (x < 0 || y < 0 || x + wide(b) > g.cols || y + high(b) > g.rows) return false
  return !others.some((o) => x < o.x + wide(o) && o.x < x + wide(b) && y < o.y + high(o) && o.y < y + high(b))
}

/** Where they all fit in `g`: in the same arrangement if possible, otherwise in the free places. */
export function arrange(g: RawGrid, group: Btn[], first?: Spot): Btn[] | null {
  const there = g.buttons.filter((b): b is Btn => !!b)
  const left = Math.min(...group.map((b) => b.x))
  const top = Math.min(...group.map((b) => b.y))
  const at = (x: number, y: number) => group.map((b) => ({ ...b, x: b.x - left + x, y: b.y - top + y }))
  const spots: Spot[] = [first ?? { x: left, y: top }]
  for (let y = 0; y < g.rows; y++) for (let x = 0; x < g.cols; x++) spots.push({ x, y })
  for (const { x, y } of spots) {
    const moved = at(x, y)
    if (moved.every((b) => fits(g, b.x, b.y, b, there))) return moved
  }
  // The biggest first, as they are harder to place.
  const order = [...group].sort((a, b) => wide(b) * high(b) - wide(a) * high(a))
  const placed: Btn[] = []
  for (const b of order) {
    const free = spots.find(({ x, y }) => fits(g, x, y, b, [...there, ...placed]))
    if (!free) return null
    placed.push({ ...b, ...free })
  }
  return placed
}

/** The state of a two-action button must not be shared with its copy. */
const fresh = (b: Btn): Btn => (b.altId ? { ...b, altId: crypto.randomUUID() } : b)

function put(g: RawGrid, group: Btn[]) {
  const from = g.buttons.length
  g.buttons.push(...group)
  return group.map((_, n) => from + n)
}

export function paste(group: Btn[], first?: Spot) {
  const g = grid()!
  if (studio.folder !== null && group.some((b) => b.folder)) return toast(tr('A folder can’t be inside another folder'))
  const placed = arrange(g, group.map(fresh), first)
  if (!placed) return toast(tr('There isn’t room for all of them: add rows or columns'))
  studio.picked = put(g, placed)
  commit()
}

export function send(page: string, move: boolean) {
  const target = studio.config!.pages[page]
  const group = chosen()
  const placed = arrange(target, move ? group : group.map(fresh))
  if (!placed) return toast(tr('There isn’t room for all of them in {0}: nothing was {1}', page, move ? tr('moved') : tr('copied')))
  put(target, placed)
  if (move) {
    take(grid()!, studio.picked)
    studio.picked = []
  }
  commit()
  toast(tr('{0} {1} to {2}', count(group.length), group.length === 1 ? (move ? tr('moved') : tr('copied')) : move ? tr('moved#many') : tr('copied#many'), page))
}

export function folder() {
  const g = grid()!
  const group = chosen()
  const left = Math.min(...group.map((b) => b.x))
  const top = Math.min(...group.map((b) => b.y))
  const inside = group.map((b) => ({ ...b, x: b.x - left, y: b.y - top }))
  const { x, y } = group[0]
  take(g, studio.picked)
  studio.picked = put(g, [{
    name: tr('Folder'), icon: 'fa-solid fa-folder', elementType: 'folder', actionType: '', actionValue: '', showLabel: true, x, y, w: 1, h: 1,
    folder: { rows: Math.max(3, ...inside.map((b) => b.y + high(b))), cols: Math.max(4, ...inside.map((b) => b.x + wide(b))), buttons: inside },
  }])
  commit()
}

/** How far the group can move without leaving the grid. */
export function shift(dx: number, dy: number) {
  const g = grid()!
  const group = chosen()
  const others = g.buttons.filter((b, i): b is Btn => !!b && !studio.picked.includes(i))
  const limit = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v))
  dx = limit(dx, -Math.min(...group.map((b) => b.x)), g.cols - Math.max(...group.map((b) => b.x + wide(b))))
  dy = limit(dy, -Math.min(...group.map((b) => b.y)), g.rows - Math.max(...group.map((b) => b.y + high(b))))
  const moved = group.map((b) => ({ x: b.x + dx, y: b.y + dy, w: wide(b), h: high(b) }))
  return { dx, dy, moved, ok: group.every((b, n) => fits(g, moved[n].x, moved[n].y, b, others)) }
}
export function moveBy(dx: number, dy: number) {
  const to = shift(dx, dy)
  if (!to.ok || (!to.dx && !to.dy)) return
  const g = grid()!
  for (const i of studio.picked) Object.assign(g.buttons[i]!, { x: g.buttons[i]!.x + to.dx, y: g.buttons[i]!.y + to.dy })
  commit()
}

export const count = (n: number) => (n === 1 ? tr('1 item') : tr('{0} items', n))
