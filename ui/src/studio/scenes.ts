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
}

const browsers = ['chrome.exe', 'msedge.exe', 'brave.exe', 'vivaldi.exe', 'opera.exe', 'chromium.exe', 'firefox.exe']
export const isBrowser = (exe: string) => browsers.includes(exe)

/** The scene with the windows and the values of now. Each app keeps what was chosen for it, and what is off stays off. */
export function kept(old: Scene, now: Scene): Scene {
  const left = [...old.windows]
  const take = (good: (w: Spot) => boolean) => {
    const at = left.findIndex(good)
    return at < 0 ? undefined : left.splice(at, 1)[0]
  }
  // Those with the same title first, or two windows of an app could trade their sites.
  const same = now.windows.map((w) => take((o) => o.path === w.path && o.title === w.title))
  const windows = now.windows.map((w, i) => {
    const its = same[i] ?? take((o) => o.path === w.path || (!!w.exe && o.exe === w.exe))
    return its ? { ...w, open: its.open, fresh: its.fresh } : w
  })
  return { ...old, windows, audio: old.audio && now.audio, lights: old.lights && (now.lights ?? old.lights), walls: old.walls && (now.walls ?? old.walls) }
}
