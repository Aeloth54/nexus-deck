// Screens and wallpapers, as Nexus keeps them on the PC.
import { api, attempt } from './store.svelte'
import { merge } from './merge'

export interface Place { x: number; y: number; w: number; h: number }
export interface Panel { inches: number; ratio: string }
export interface Monitor { id: string; name: string; primary: boolean; area: Place; place: Place; guessed: Place; panel: Panel }
/** `x` and `y`: the point of the photo that sits in the center, from 0 to 1. */
export interface View { zoom: number; x: number; y: number }
export interface WallSet {
  id: string; name: string; span: boolean
  /** Without `span`: the same picture on every screen. */
  same: boolean; sources: Record<string, string>; minutes: number; shuffle: boolean
  views: Record<string, Record<string, View>>
}
interface Settings { mouse: boolean; places: Record<string, Place>; panels: Record<string, Panel>; sets: WallSet[]; active: string | null }
interface Now {
  settings: Settings
  revision: string
  monitors: Monitor[]
  mouse: 'off' | 'on' | 'game' | 'one' | 'failed'
  /** The file in use: per screen, or under '' if it's spread across all. */
  shown: Record<string, string>
  error: string | null
}

export const desk = $state({ now: null as Now | null })
// While editing, what comes from the PC must not overwrite.
let busy = 0
/** The settings on the PC this edit started from. */
let base = { text: '{}', revision: '' }
function known(now: Now) {
  base = { text: JSON.stringify(now.settings), revision: now.revision }
  desk.now = now
}
export async function read() {
  if (busy) return
  const fresh = await api<Now>('screens').catch(() => null)
  if (fresh && !busy) known(fresh)
}
export const hold = () => void busy++
export const release = () => void busy--
let turn: Promise<unknown> = Promise.resolve()
export async function save() {
  hold()
  // One at a time: each starts from what the previous one left.
  await (turn = turn.then(() => attempt(push())))
  release()
  setTimeout(read, 300)
}
async function push() {
  for (let tries = 3; ; tries--) {
    const text = JSON.stringify(desk.now!.settings)
    try {
      const { revision } = await api<{ revision: string }>(`screens?revision=${base.revision}`, 'PUT', JSON.parse(text))
      base = { text, revision }
      return
    } catch (e) {
      if ((e as { code?: number }).code !== 409 || !tries) throw e
      // Meanwhile the phone switched group: its choice stays, and so do the edits made here.
      const fresh = await api<Now>('screens')
      const settings = merge(JSON.parse(base.text), $state.snapshot(desk.now!.settings), fresh.settings)
      known(fresh)
      desk.now!.settings = settings
    }
  }
}

/** Two identical screens are told apart by a number. */
export function title(m: Monitor) {
  const same = desk.now!.monitors.filter((o) => o.name === m.name)
  return same.length < 2 ? m.name : `${m.name}, ${same.indexOf(m) + 1}`
}
export function around(places: Place[]): Place {
  const x = Math.min(...places.map((p) => p.x))
  const y = Math.min(...places.map((p) => p.y))
  return { x, y, w: Math.max(...places.map((p) => p.x + p.w)) - x, h: Math.max(...places.map((p) => p.y + p.h)) - y }
}
