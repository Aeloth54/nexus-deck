// The pieces of the bar and how they move: the same in the Studio and on the bar itself.
import { tr } from '../tr'

export type Zone = 'start' | 'center' | 'end'
export type Layout = Record<Zone, string[]>
export const ZONES: Zone[] = ['start', 'center', 'end']

/** Name and icon. */
export const modules: Record<string, [string, string]> = {
  start: [tr('Start#menu'), 'fa-table-cells-large'], apps: [tr('Apps'), 'fa-window-restore'], media: [tr('Music'), 'fa-music'],
  tray: [tr('App icons'), 'fa-icons'], stats: [tr('Meters'), 'fa-microchip'], ai: [tr('AI limits'), 'fa-robot'],
  desks: [tr('Desktops#virtual'), 'fa-clone'], using: [tr('Microphone and camera'), 'fa-microphone'],
  net: [tr('Network'), 'fa-wifi'], volume: [tr('Volume'), 'fa-volume-high'],
  weather: [tr('Weather'), 'fa-cloud-sun'], battery: [tr('Batteries'), 'fa-battery-half'], light: [tr('Displays'), 'fa-display'],
  shot: [tr('Picture of the screen'), 'fa-camera'],
  awake: [tr('Keep the PC awake'), 'fa-mug-hot'],
  scenes: [tr('Scenes'), 'fa-clapperboard'],
  phone: [tr('Phone'), 'fa-mobile-screen'],
  dictate: [tr('Dictate'), 'fa-microphone-lines'],
  quick: [tr('Quick settings'), 'fa-toggle-on'], keys: [tr('Keyboard language'), 'fa-keyboard'], desktop: [tr('Show the desktop'), 'fa-window-minimize'],
  notices: [tr('Notifications'), 'fa-bell'], clock: [tr('Clock'), 'fa-clock'],
}

/** Where a piece goes when it's added. */
export const home = (id: string): Zone => (['start', 'desks', 'apps'].includes(id) ? 'start' : id === 'media' ? 'center' : 'end')

export const zoneOf = (all: Layout, id: string) => ZONES.find((z) => all[z].includes(id))

/** `at` counts the others in the zone. Without a zone it's taken off the bar. */
export function moved(all: Layout, id: string, zone?: Zone, at = Infinity): Layout {
  const next = Object.fromEntries(ZONES.map((z) => [z, all[z].filter((m) => m !== id)])) as Layout
  if (zone) next[zone].splice(at, 0, id)
  return next
}

/** One place back or forward; past the end it goes to the next zone. */
export function stepped(all: Layout, id: string, by: 1 | -1): Layout {
  const zone = zoneOf(all, id)
  if (!zone) return all
  const at = all[zone].indexOf(id) + by
  if (at >= 0 && at < all[zone].length) return moved(all, id, zone, at)
  const next = ZONES[ZONES.indexOf(zone) + by]
  return next ? moved(all, id, next, by > 0 ? 0 : Infinity) : all
}
