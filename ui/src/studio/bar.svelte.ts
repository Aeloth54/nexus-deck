// The settings of the bar: saved at every change, and undone together with the pages.
import type { Edge, Look, Pin } from '../bar/host.svelte'
import type { Layout } from '../bar/modules'
import type { Place } from './monitors.svelte'
import type { Snap } from './places'
import { toast } from '../link.svelte'
import { api, note, type Step } from './store.svelte'

export interface Monitor { id: string; name: string; primary: boolean; place: Place; wide: number; usual: string[] }
interface Bar extends Layout { on: boolean; look: Look; screens: Record<string, Edge>; pins: Pin[]; city: string; tongue: string; tint: boolean; words: boolean; start_on: string; start_center: boolean; bare: boolean; win_key: boolean; clips: boolean; ask: boolean; cut: boolean; take: boolean; color: boolean; alt_tab: boolean; desk_tab: boolean; hide: boolean; levels: boolean; alone: boolean; gaps: boolean; snap: boolean; layouts: Record<string, string[]> }
type Some = Partial<Record<keyof Bar, unknown>>

class Edited {
  bar = $state<Bar | null>(null)
  monitors = $state<Monitor[]>([])
  layouts = $state.raw<Snap[]>([])
  /** The part of the page of the bar that is open. */
  tab = $state<'content' | 'look' | 'windows'>('content')
  why = $state('')
}
export const edited = new Edited()
const shortcuts = ['win_key', 'clips', 'ask', 'cut', 'take', 'color', 'alt_tab', 'desk_tab']
const tabs: Partial<Record<string, Edited['tab']>> = { ...Object.fromEntries(['screens', 'look', 'alone', 'hide', 'levels', 'tint', 'start_on', 'start_center', 'bare'].map((k) => [k, 'look'])), gaps: 'windows', snap: 'windows', layouts: 'windows' }
/** Something isn't changed without its place being seen. */
function show(key: string) {
  if (key !== 'on') edited.tab = tabs[key] ?? 'content'
  location.hash = shortcuts.includes(key) ? 'tools' : 'bar'
}
/** As it is on the PC. */
let saved: Bar | null = null
let busy = 0

/** `held`: something is being dragged, and what arrives must not move it. */
export async function read(held = () => false) {
  if (busy || held()) return
  const now = await api<{ bar: Bar; monitors: Monitor[]; layouts: Snap[] }>('bar').catch((e: Error) => void (edited.why = e.message))
  if (!now || busy || held()) return
  edited.why = ''
  saved = structuredClone(now.bar)
  Object.assign(edited, now)
}

async function put(bar: Bar, keys: string[]) {
  if (keys.includes('pins')) await api('bar/pins', 'PUT', bar.pins)
  if (keys.some((k) => k !== 'pins')) await api('bar', 'PUT', bar)
}

/** Only what that change had touched: the rest may have changed elsewhere since. */
const back = (old: Some): Step => async () => {
  busy++
  try {
    const { bar } = await api<{ bar: Bar }>('bar')
    const again = Object.fromEntries(Object.keys(old).map((k) => [k, bar[k as keyof Bar]]))
    Object.assign(bar, old)
    await put(bar, Object.keys(old))
    saved = structuredClone(bar)
    edited.bar = bar
    show(Object.keys(old)[0])
    return back(again)
  } finally {
    busy--
  }
}

/** To call after every change to `edited.bar`. */
export async function save() {
  const bar = $state.snapshot(edited.bar) as Bar
  const before = saved!
  const keys = (Object.keys(bar) as (keyof Bar)[]).filter((k) => JSON.stringify(bar[k]) !== JSON.stringify(before[k]))
  if (!keys.length) return
  saved = bar
  busy++
  const forget = note(back(Object.fromEntries(keys.map((k) => [k, before[k]]))))
  try {
    await put(bar, keys)
  } catch (e) {
    forget()
    toast((e as Error).message)
    // Only what wasn't saved goes back.
    const old = Object.fromEntries(keys.map((k) => [k, before[k]]))
    if (saved) Object.assign(saved, structuredClone(old))
    if (edited.bar) Object.assign(edited.bar, structuredClone(old))
  } finally {
    busy--
  }
}
