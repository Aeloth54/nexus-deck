// The scenes as they are saved on the PC.

export interface Spot {
  path: string; exe: string; name: string; title: string
  screen: string
  /** x, y, width and height, from 0 to 1 of the screen. */
  part: [number, number, number, number]
  state: 'normal' | 'full' | 'away'
  /** The sites of a browser, or a folder. */
  open: string[]
  fresh: boolean
  /** Its desktop of Windows, from 0. Nothing: the one in use. */
  desk: number | null
}
export interface Scene {
  id: string; name: string; icon: string
  windows: Spot[]
  alone: boolean
  audio: { output: [string, string] | null; levels: Record<string, number> } | null
  lights: Record<string, number> | null
  walls: string | null
  page: string | null
  home: string | null
  /** The desktop to end on. Nothing: the one it was started from. */
  desk: number | null
  /** It starts by itself: at a time, on some days from 0 for Monday (none: every day), or with the PC. */
  at: string | null
  days: number[]
  boot: boolean
}

type Part = Spot['part']
const near = (n: number, low: number, high: number) => Math.min(high, Math.max(low, n))
/** The lines a window sticks to: edges, thirds and halves. */
const lines = [0, 0.25, 1 / 3, 0.5, 2 / 3, 0.75, 1]
const stick = (n: number, reach = 0.015) => lines.find((l) => Math.abs(l - n) < reach) ?? n
/** Moved on its screen, by parts of it. */
export function shifted([x, y, w, h]: Part, dx: number, dy: number, loose = false): Part {
  const to = (from: number, by: number, size: number) => {
    const at = near(from + by, 0, Math.max(0, 1 - size))
    if (loose) return at
    const [start, end] = [stick(at), stick(at + size)]
    return start !== at ? start : near(end - size, 0, 1)
  }
  return [to(x, dx, w), to(y, dy, h), w, h]
}
export function sized([x, y, w, h]: Part, dx: number, dy: number, loose = false): Part {
  const to = (from: number, size: number, by: number) => {
    const end = near(from + size + by, from + 0.1, 1)
    return (loose ? end : stick(end)) - from
  }
  return [x, y, to(x, w, dx), to(y, h, dy)]
}
export const empty = (name: string): Scene => ({ id: crypto.randomUUID(), name, icon: 'fa-solid fa-clapperboard', windows: [], alone: false, audio: null, lights: null, walls: null, page: null, home: null, desk: null, at: null, days: [], boot: false })

const browsers = ['chrome.exe', 'msedge.exe', 'brave.exe', 'vivaldi.exe', 'opera.exe', 'chromium.exe', 'firefox.exe']
export const isBrowser = (exe: string) => browsers.includes(exe)

/** How many desktops a scene needs; 0 if it leaves them alone. */
export const desksOf = (s: Scene) => Math.max(-1, ...[s.desk, ...s.windows.map((w) => w.desk)].map((d) => d ?? -1)) + 1
/** Each window to its desktop, or all where the user is. */
export function spread(s: Scene, on: boolean) {
  for (const w of s.windows) w.desk = on ? (w.desk ?? 0) : null
  s.desk = on ? (s.desk ?? 0) : null
}

/** The scene with the windows and the values of now. Each app keeps what was chosen for it, and what is off stays off. */
export function kept(old: Scene, now: Scene): Scene {
  const left = [...old.windows]
  const far = desksOf(old) > 0
  const found = now.windows.filter((w) => far || w.desk === now.desk).map((w) => ({ ...w, desk: far ? (w.desk ?? 0) : null }))
  const take = (good: (w: Spot) => boolean) => {
    const at = left.findIndex(good)
    return at < 0 ? undefined : left.splice(at, 1)[0]
  }
  // Those with the same title first, or two windows of an app could trade their sites.
  const same = found.map((w) => take((o) => o.path === w.path && o.title === w.title))
  const windows = found.map((w, i) => {
    const its = same[i] ?? take((o) => o.path === w.path || (!!w.exe && o.exe === w.exe))
    return its ? { ...w, open: its.open, fresh: its.fresh } : w
  })
  return { ...old, windows, audio: old.audio && now.audio, lights: old.lights && (now.lights ?? old.lights), walls: old.walls && (now.walls ?? old.walls) }
}
