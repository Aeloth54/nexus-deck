// The apps pinned in the Start menu, alone or in groups.
export interface Pinned { name: string; path: string; exe: string }
export interface Tile extends Pinned { items: Pinned[] }

const same = (a: Pinned, b: Pinned) => a.path === b.path
export const has = (all: Tile[], app: { path: string }) => all.some((t) => t.path === app.path || t.items.some((i) => i.path === app.path))
export const added = (all: Tile[], app: Pinned): Tile[] => (has(all, app) ? all : [...all, { name: app.name, path: app.path, exe: app.exe, items: [] }])
/** From wherever it is. A group left with one app is that app. */
export function without(all: Tile[], app: { path: string }): Tile[] {
  return all.flatMap((t): Tile[] => {
    if (!t.items.length) return t.path === app.path ? [] : [t]
    const items = t.items.filter((i) => i.path !== app.path)
    return items.length > 1 ? [{ ...t, items }] : items.map((i) => ({ ...i, items: [] }))
  })
}
/** `at`: before which one, among those that stay. */
export function placed(all: Tile[], from: number, at: number): Tile[] {
  const rest = all.filter((_, i) => i !== from)
  rest.splice(at, 0, all[from])
  return rest
}
/** One onto another: they become a group, or go into the one that is there. */
export function joined(all: Tile[], from: number, onto: number, name: string): Tile[] {
  const [one, other] = [all[from], all[onto]]
  if (from === onto || !one || !other) return all
  const apps = (t: Tile) => (t.items.length ? t.items : [{ name: t.name, path: t.path, exe: t.exe }])
  const items = [...apps(other), ...apps(one)].filter((a, i, list) => list.findIndex((b) => same(a, b)) === i)
  const group: Tile = { name: other.items.length ? other.name : one.items.length ? one.name : name, path: '', exe: '', items }
  return all.map((t, i) => (i === onto ? group : t)).filter((_, i) => i !== from)
}
