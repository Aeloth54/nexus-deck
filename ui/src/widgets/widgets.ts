// The widgets of the desktop: what there is, and how they are laid on a screen.

import type { Chosen } from './look'

export type Kind = 'clock' | 'note' | 'sound' | 'voice' | 'stats' | 'agenda' | 'lyrics' | 'weather' | 'media'
export interface Widget {
  id: string
  kind: Kind
  screen: string
  /** From 0 to 1, as parts of the screen. */
  x: number
  y: number
  w: number
  h: number
  look: Chosen
  text: string
}
/** In points. */
export interface Size { w: number; h: number }
export interface Box extends Size { x: number; y: number }

/** Widgets keep to this grid, in points. */
export const STEP = 10
/** How big they start, and how small they can get. */
export const SIZES: Record<Kind, { start: Size; least: Size }> = {
  clock: { start: { w: 300, h: 150 }, least: { w: 120, h: 60 } },
  note: { start: { w: 260, h: 220 }, least: { w: 140, h: 80 } },
  sound: { start: { w: 460, h: 140 }, least: { w: 140, h: 50 } },
  voice: { start: { w: 300, h: 100 }, least: { w: 140, h: 50 } },
  stats: { start: { w: 260, h: 130 }, least: { w: 160, h: 110 } },
  agenda: { start: { w: 280, h: 260 }, least: { w: 180, h: 90 } },
  lyrics: { start: { w: 420, h: 200 }, least: { w: 160, h: 50 } },
  weather: { start: { w: 300, h: 150 }, least: { w: 110, h: 50 } },
  media: { start: { w: 360, h: 130 }, least: { w: 150, h: 60 } },
}

export const boxOf = (w: Widget, screen: Size): Box => ({ x: w.x * screen.w, y: w.y * screen.h, w: w.w * screen.w, h: w.h * screen.h })
export const partOf = (b: Box, screen: Size): Box => ({ x: b.x / screen.w, y: b.y / screen.h, w: b.w / screen.w, h: b.h / screen.h })

const step = (n: number) => Math.round(n / STEP) * STEP
const within = (n: number, low: number, high: number) => Math.min(Math.max(n, low), Math.max(low, high))

/** Moved by so much, on the grid and inside the screen. */
export function move(b: Box, dx: number, dy: number, screen: Size): Box {
  return { ...b, x: within(step(b.x + dx), 0, screen.w - b.w), y: within(step(b.y + dy), 0, screen.h - b.h) }
}

export function resize(b: Box, dx: number, dy: number, screen: Size, least: Size): Box {
  return { ...b, w: within(step(b.w + dx), least.w, screen.w - b.x), h: within(step(b.h + dy), least.h, screen.h - b.y) }
}

/** Bigger or smaller around its middle, and still on the screen. */
export function grown(b: Box, by: number, screen: Size, least: Size): Box {
  const w = within(step(b.w * by), least.w, screen.w), h = within(step(b.h * by), least.h, screen.h)
  return { x: within(b.x + (b.w - w) / 2, 0, screen.w - w), y: within(b.y + (b.h - h) / 2, 0, screen.h - h), w, h }
}

/** A line two things are aligned on: `x` is a vertical one. */
export interface Guide { axis: 'x' | 'y'; at: number; from: number; to: number }
/** Kept between two widgets, and from the edges of the screen. */
const GAP = 20

/** On one axis, how far to go to be aligned, and with what. */
function pull(mine: { at: number; middle?: boolean; first?: boolean }[], others: Box[], screen: Size, axis: 'x' | 'y', reach: number) {
  const side = axis === 'x' ? 'w' : 'h'
  const all: Box = { x: 0, y: 0, ...screen }
  let best: { by: number; at: number; with: Box } | undefined
  const look = (from: number, to: number, box: Box) => {
    if (Math.abs(to - from) <= reach && (!best || Math.abs(to - from) < Math.abs(best.by) - 0.01)) best = { by: to - from, at: to, with: box }
  }
  for (const { at, middle, first } of mine)
    for (const box of [all, ...others]) {
      const [start, end] = [box[axis], box[axis] + box[side]]
      if (middle) {
        look(at, (start + end) / 2, box)
        continue
      }
      look(at, start, box)
      look(at, end, box)
      // Inside the screen, but outside the others.
      if (box === all ? first : !first) look(at, start + (first ? GAP : -GAP), box)
      if (box === all ? !first : first) look(at, end + (first ? GAP : -GAP), box)
    }
  return best
}
const guide = (axis: 'x' | 'y', at: number, a: Box, b: Box): Guide => {
  const [cross, side] = axis === 'x' ? (['y', 'h'] as const) : (['x', 'w'] as const)
  return { axis, at, from: Math.min(a[cross], b[cross]), to: Math.max(a[cross] + a[side], b[cross] + b[side]) }
}

/** Aligned with the screen or with another widget, if closer than `reach`; otherwise on the grid. `sizing`: only its far corner moves. */
export function align(from: Box, dx: number, dy: number, others: Box[], screen: Size, reach: number, sizing?: Size): { box: Box; guides: Guide[] } {
  const box = sizing ? resize(from, dx, dy, screen, sizing) : move(from, dx, dy, screen)
  const found: { axis: 'x' | 'y'; at: number; with: Box }[] = []
  for (const axis of ['x', 'y'] as const) {
    const side = axis === 'x' ? 'w' : 'h'
    const by = axis === 'x' ? dx : dy
    const least = sizing?.[side] ?? 0
    const start = sizing ? from[axis] : within(from[axis] + by, 0, screen[side] - from[side])
    const size = sizing ? within(from[side] + by, least, screen[side] - start) : from[side]
    const far = { at: start + size }
    const near = pull(sizing ? [far] : [{ at: start, first: true }, { at: start + size / 2, middle: true }, far], others, screen, axis, reach)
    if (!near) continue
    const [to, long] = sizing ? [start, size + near.by] : [start + near.by, size]
    if (to < -0.01 || to + long > screen[side] + 0.01 || long < least) continue
    box[axis] = to
    box[side] = long
    found.push({ axis, at: near.at, with: near.with })
  }
  return { box, guides: found.map((f) => guide(f.axis, f.at, box, f.with)) }
}

/** The first free place, from the top right going down: icons are on the left. */
export function free(size: Size, taken: Box[], screen: Size): Box {
  const [edge, gap] = [40, 20]
  const w = Math.min(size.w, screen.w), h = Math.min(size.h, screen.h)
  for (let x = screen.w - w - edge; x >= 0; x -= gap)
    for (let y = edge * 2; y + h + edge <= screen.h; y += gap)
      if (!taken.some((t) => x < t.x + t.w + gap && t.x < x + w + gap && y < t.y + t.h + gap && t.y < y + h + gap)) return { x: step(x), y: step(y), w, h }
  return { x: step((screen.w - w) / 2), y: step((screen.h - h) / 2), w, h }
}

/** Another one like it, in a free place of the same screen. */
export const twin = (w: Widget, id: string, all: Widget[], screen: Size): Widget => {
  const taken = all.filter((o) => o.screen === w.screen).map((o) => boxOf(o, screen))
  return { ...w, id, look: { ...w.look }, ...partOf(free(boxOf(w, screen), taken, screen), screen) }
}
