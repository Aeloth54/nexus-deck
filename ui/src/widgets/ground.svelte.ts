// The program that holds the desktop (`crates/nexus-app/src/widgets.rs`): its windows and what can be heard.
import type { Widget } from './widgets'

const tauri = location.pathname.startsWith('/ground')
  && (window as { __TAURI_INTERNALS__?: { invoke<T>(name: string, values?: object): Promise<T> } }).__TAURI_INTERNALS__
const ask = <T>(name: string, values?: object) => (tauri ? tauri.invoke<T>(name, values) : Promise.resolve(null))

export const ground = $state({ widgets: [] as Widget[] })
/** Where the widgets are: the rest of the window lets the mouse through. */
export const shape = (shapes: [number, number, number, number][]) => void ask('ground_shape', { shapes })

/** Above everything on the desktop, with the keyboard. */
export const lift = () => void ask('ground_lift')

export type Wave = 'sound' | 'voice'
type Draw = (bars: number[]) => void
/** Not state: 30 times a second, only the canvas has to know. */
const drawing: Record<Wave, Set<Draw>> = { sound: new Set(), voice: new Set() }
export function hear(wave: Wave, draw: Draw) {
  drawing[wave].add(draw)
  return () => void drawing[wave].delete(draw)
}

export function start() {
  const show = (widgets: Widget[]) => (ground.widgets = widgets)
  const wave = (name: Wave, bars: number[]) => drawing[name].forEach((draw) => draw(bars))
  Object.assign(window, { nexusGround: show, nexusWave: wave })
  // `s` or `v`, then a letter for each bar: a space is 0.
  const view = (window as { chrome?: { webview?: EventTarget } }).chrome?.webview
  view?.addEventListener('message', (e) => {
    const text: unknown = (e as MessageEvent).data
    if (typeof text === 'string') wave(text[0] === 'v' ? 'voice' : 'sound', Array.from({ length: text.length - 1 }, (_, i) => text.charCodeAt(i + 1) - 32))
  })
  ask<Widget[]>('ground_state').then((now) => now && show(now))
}
