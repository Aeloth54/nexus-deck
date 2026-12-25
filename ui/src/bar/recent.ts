// What was opened from the search, kept on this PC: the most used comes first.
const read = <T>(key: string, none: T): T => {
  try {
    return JSON.parse(localStorage.getItem(key) ?? '') as T
  } catch {
    return none
  }
}
const write = (key: string, value: unknown) => {
  try {
    localStorage.setItem(key, JSON.stringify(value))
  } catch {
    // Without room it goes on without memory.
  }
}

/** How many times each path was opened. */
export const used = () => new Map(read<[string, number][]>('used', []))
export function use(path: string) {
  const all = used()
  const times = (all.get(path) ?? 0) + 1
  // The latest at the end; the oldest go away.
  all.delete(path)
  all.set(path, times)
  write('used', [...all].slice(-200))
}

/** The last commands, the latest first. */
export const commands = () => read<string[]>('commands', [])
export const command = (text: string) => write('commands', [text, ...commands().filter((c) => c !== text)].slice(0, 8))
