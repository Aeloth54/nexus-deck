// Merges two edits that started from the same configuration.

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
const plain = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v)

/** The keys in the right order: it matters, because it's the order of the pages. Mine wins only if I changed it. */
function order(base: object, mine: object, theirs: object) {
  const [b, m, t] = [base, mine, theirs].map(Object.keys)
  const moved = !same(b.filter((k) => m.includes(k)), m.filter((k) => b.includes(k)))
  return [...new Set(moved ? [...m, ...t] : [...t, ...m])]
}

/**
 * `mine` and `theirs` start from `base`. Where they changed different things both count, where
 * they changed the same one `mine` does. `undefined`: it isn't there.
 */
export function merge(base: unknown, mine: unknown, theirs: unknown, key = ''): any {
  if (same(mine, base)) return theirs
  if (same(theirs, base) || same(mine, theirs)) return mine
  if (plain(base) && plain(mine) && plain(theirs)) {
    const made: Record<string, unknown> = {}
    for (const k of order(base, mine, theirs)) {
      const value = merge(base[k], mine[k], theirs[k], k)
      if (value !== undefined) made[k] = value
    }
    return made
  }
  // A button always keeps its place in the list; in the other lists a place says nothing.
  if (key === 'buttons' && Array.isArray(base) && Array.isArray(mine) && Array.isArray(theirs)) {
    const kept = Math.max(base.length, mine.length)
    const made = Array.from({ length: kept }, (_, i) => merge(base[i] ?? null, mine[i] ?? null, theirs[i] ?? null))
    // Buttons added by the others go last, if I already took that place.
    for (let i = base.length; i < theirs.length; i++) if (theirs[i] && !same(made[i], theirs[i])) made.push(theirs[i])
    while (made.length && made.at(-1) === null) made.pop()
    return made
  }
  // Lists of things with a name of their own, such as scenes and widgets: each one is merged by itself.
  if ([base, mine, theirs].every(named)) {
    const [b, m, t] = [base, mine, theirs].map((list) => Object.fromEntries((list as { id: string }[]).map((x) => [`:${x.id}`, x])))
    return Object.values(merge(b, m, t))
  }
  return mine
}
function named(list: unknown): boolean {
  if (!Array.isArray(list) || !list.every((x) => plain(x) && typeof x.id === 'string')) return false
  return new Set(list.map((x) => x.id)).size === list.length
}
