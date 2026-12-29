// How the widgets look: what can be chosen, and what each kind starts from.
import { SIZES, type Kind, type Size, type Widget } from './widgets.ts'

export interface Look {
  style: string
  /** A family of the PC; empty for the one of Nexus. */
  font: string
  weight: number
  size: number
  spacing: number
  align: 'left' | 'center' | 'right'
  color: string
  accent: string
  /** Where the accent fades to; empty if it doesn't. */
  second: string
  back: string
  /** How much of the background can be seen; 0 is straight on the wallpaper. */
  fill: number
  round: number
  border: number
  shadow: 'none' | 'soft' | 'glow'
  opacity: number
  seconds: boolean
  twelve: boolean
  date: boolean
  /** At the size it starts from: a wider wave has more of them. */
  bars: number
  thick: number
  gain: number
  /** From the top down. */
  flip: boolean
  /** The accent is the color of the music. */
  tint: boolean
}
/** Only what was chosen: the PC writes `null` for the rest. */
export type Chosen = { [K in keyof Look]?: Look[K] | null }

const COMMON: Look = {
  style: '', font: 'Segoe UI Variable Display', weight: 400, size: 100, spacing: 0, align: 'center',
  color: '#ffffff', accent: '#dcb86f', second: '', back: '#0f1218', fill: 0, round: 20, border: 0, shadow: 'soft', opacity: 100,
  seconds: false, twelve: false, date: true, bars: 48, thick: 55, gain: 100, flip: false, tint: false,
}
const OWN: Record<Kind, Partial<Look>> = {
  clock: { style: 'big', weight: 300, spacing: -2 },
  note: { fill: 72, align: 'left' },
  sound: { style: 'bars', second: '#6fb4f8' },
  voice: { style: 'line', accent: '#6fb4f8' },
  stats: { style: 'rings', weight: 500 },
  agenda: { fill: 72, align: 'left' },
  lyrics: { style: 'lines', weight: 600 },
  weather: { style: 'now', weight: 300 },
  media: { style: 'card', fill: 72, align: 'left' },
}
/** The drawings of each kind. */
export const STYLES: Partial<Record<Kind, string[]>> = {
  clock: ['big', 'side', 'stack', 'day', 'analog'],
  sound: ['bars', 'rise', 'blocks', 'line', 'ring'],
  voice: ['bars', 'rise', 'blocks', 'line', 'ring'],
  stats: ['rings', 'bars', 'numbers'],
  lyrics: ['lines', 'one'],
  weather: ['now', 'hours', 'days'],
  media: ['card', 'cover', 'text'],
}

/** The colors of the theme. `other`: the one of the waves next to the main one. */
export interface Paints { accent: string; other: string; back: string; color: string; light: boolean }
function dressed(kind: Kind, look: Partial<Look>, from: Paints): Partial<Look> {
  const filled = (look.fill ?? OWN[kind].fill ?? COMMON.fill) >= 50
  // Dark on the wallpaper it couldn't be read: only those with a background follow a light theme.
  if (from.light && !filled) return {}
  return {
    accent: kind === 'voice' ? from.other : from.accent, back: from.back,
    ...(kind === 'sound' && { second: from.other }), ...(from.light && { color: from.color }),
  }
}

export function full(widget: Pick<Widget, 'kind' | 'look'>, from?: Paints): Look {
  const chosen = Object.entries(widget.look ?? {}).filter(([, value]) => value != null)
  const own = Object.fromEntries(chosen) as Partial<Look>
  const look: Look = { ...COMMON, ...OWN[widget.kind], ...(from && dressed(widget.kind, own, from)), ...own }
  const styles = STYLES[widget.kind]
  if (styles && !styles.includes(look.style)) look.style = styles[0]
  return look
}

/** With the colors of what is playing, if it was asked. */
export const tinted = (look: Look, media: { accent: string | null; second: string | null } | null): Look =>
  look.tint && media?.accent ? { ...look, accent: media.accent, second: look.second && (media.second ?? media.accent) } : look

/** These grow until they fill their place, so their size can only go down. */
export const fills = (kind: Kind, style: string) => kind === 'clock' || (kind === 'stats' && style !== 'bars') || (kind === 'weather' && style === 'now')

/** What a ready look changes; the drawing, the size and the options stay. */
const PAINT = ['font', 'weight', 'spacing', 'color', 'accent', 'second', 'back', 'fill', 'round', 'border', 'shadow', 'opacity'] as const
type Paint = Pick<Look, (typeof PAINT)[number]>
export const paint = (look: Look) => Object.fromEntries(PAINT.map((key) => [key, look[key]])) as unknown as Paint

const ready = (own: Partial<Paint>): Paint => ({ ...paint(COMMON), ...own })
export const READY: Record<string, Paint> = {
  clean: ready({ weight: 300, accent: '#ffffff', spacing: -2 }),
  night: ready({ fill: 80, shadow: 'none' }),
  paper: ready({ color: '#1c2027', accent: '#3b6fd4', back: '#f7f5f0', fill: 92, shadow: 'none' }),
  glass: ready({ accent: '#ffffff', back: '#ffffff', fill: 16, round: 28, border: 1 }),
  neon: ready({ font: 'Bahnschrift', color: '#e8fbff', accent: '#22e0ff', second: '#ff4fd8', back: '#0a0714', fill: 55, round: 14, border: 2, shadow: 'glow' }),
  sunset: ready({ weight: 600, accent: '#ff9a5a', second: '#ff5f8f', back: '#2a1526', fill: 60 }),
  terminal: ready({ font: 'Cascadia Mono', color: '#b6f7c1', accent: '#3ddc84', back: '#06100a', fill: 85, round: 4, border: 1, shadow: 'none' }),
  sticky: ready({ font: 'Segoe Print', color: '#3a2f0b', accent: '#8a5a00', back: '#ffe27a', fill: 100, round: 3, shadow: 'none' }),
}

/** How many bars fit: they keep their size, whatever the size of the widget. */
export function fitting(kind: 'sound' | 'voice', look: Pick<Look, 'style' | 'bars'>, size: Size): number {
  const { start } = SIZES[kind]
  const part = look.style === 'ring' ? Math.min(size.w, size.h) / Math.min(start.w, start.h) : size.w / start.w
  return Math.max(6, Math.round(look.bars * part))
}

/** What was heard, in as many bars as asked, from 0 to 1. */
export function spread(all: number[], count: number, gain: number): number[] {
  return Array.from({ length: count }, (_, i) => {
    let level: number
    if (count > all.length) {
      const at = (i * (all.length - 1)) / (count - 1), low = Math.floor(at)
      level = all[low] + ((all[low + 1] ?? all[low]) - all[low]) * (at - low)
    } else level = Math.max(...all.slice(Math.floor((i * all.length) / count), Math.floor(((i + 1) * all.length) / count)))
    return Math.min(1, Math.max(0, (level / 100) * (gain / 100)))
  })
}
