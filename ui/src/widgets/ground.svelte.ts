// The program that holds the desktop (`crates/nexus-app/src/widgets.rs`): its windows and what can be heard.
import type { Widget } from './widgets'

const tauri = location.pathname.startsWith('/ground')
  && (window as { __TAURI_INTERNALS__?: { invoke<T>(name: string, values?: object): Promise<T> } }).__TAURI_INTERNALS__
const ask = <T>(name: string, values?: object) => (tauri ? tauri.invoke<T>(name, values) : Promise.resolve(null))

export const ground = $state({
  widgets: [] as Widget[],
  /** The waves Nexus draws by itself: here there's only their place. */
  drawn: [] as string[],
})
/** Where the widgets are: the rest of the window lets the mouse through. */
export const shape = (shapes: [number, number, number, number][]) => void ask('ground_shape', { shapes })

let asked = ''
/** The waves of this screen, for Nexus to draw: it answers with the ones it can. */
export function waves(list: object[]) {
  const now = JSON.stringify(list)
  if (now === asked || (!asked && !list.length)) return
  asked = now
  void ask('ground_waves', { waves: list })
}

/** Above everything on the desktop, with the keyboard. */
export const lift = () => void ask('ground_lift')

/** The Studio, on the look of that widget. */
export const dress = (id: string) => void ask('ground_studio', { id })

export type Wave = 'sound' | 'voice'
type Draw = (bars: number[]) => void
/** Not state: 30 times a second, only the canvases have to know. */
const drawing: Record<Wave, Set<Draw>> = { sound: new Set(), voice: new Set() }
export function hear(wave: Wave, draw: Draw) {
  drawing[wave].add(draw)
  return () => void drawing[wave].delete(draw)
}

export function start() {
  const show = (widgets: Widget[]) => (ground.widgets = widgets)
  // All in the same frame: each one of its own would be another whole turn of the graphics card.
  const waiting = new Map<Wave, number[]>()
  const flush = () => {
    for (const [name, bars] of waiting) drawing[name].forEach((draw) => draw(bars))
    waiting.clear()
  }
  const wave = (name: Wave, bars: number[]) => {
    if (!waiting.size) requestAnimationFrame(flush)
    waiting.set(name, bars)
  }
  Object.assign(window, { nexusGround: show, nexusWave: wave, nexusDrawn: (ids: string[]) => (ground.drawn = ids) })
  // `s` or `v`, then a letter for each bar: a space is 0.
  const view = (window as { chrome?: { webview?: EventTarget } }).chrome?.webview
  view?.addEventListener('message', (e) => {
    const text: unknown = (e as MessageEvent).data
    if (typeof text === 'string') wave(text[0] === 'v' ? 'voice' : 'sound', Array.from({ length: text.length - 1 }, (_, i) => text.charCodeAt(i + 1) - 32))
  })
  ask<Widget[]>('ground_state').then((now) => now && show(now))
}
