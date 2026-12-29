// The pieces of the bar moved with the mouse or the keyboard, on the bar itself and in the Studio.
import { moved, stepped, ZONES, zoneOf, type Layout } from './modules'

interface About {
  now: () => Layout
  box: () => HTMLElement | undefined
  /** Where the pieces that aren't on the bar are. */
  out?: () => HTMLElement | undefined
  upright: () => boolean
  save: (layout: Layout) => void
}

/** How far a place is from the pointer. */
function far(el: Element, x: number, y: number) {
  const r = el.getBoundingClientRect()
  return Math.hypot(Math.max(r.left - x, 0, x - r.right), Math.max(r.top - y, 0, y - r.bottom))
}

export class Arranger {
  /** Its own copy while something moves: what arrives meanwhile must not move it under the pointer. */
  layout = $state.raw<Layout | null>(null)
  held = $state('')
  #about: About
  constructor(about: About) {
    this.#about = about
  }
  #copy(): Layout {
    const { start, center, end } = this.#about.now()
    return { start: [...start], center: [...center], end: [...end] }
  }
  down(e: PointerEvent, id: string) {
    if (e.button) return
    e.preventDefault()
    this.layout = this.#copy()
    this.held = id
  }
  move = (e: PointerEvent) => {
    const box = this.#about.box()
    if (!this.held || !this.layout || !box) return
    const { clientX: x, clientY: y } = e
    const out = this.#about.out?.()
    if (out && !far(out, x, y)) {
      if (zoneOf(this.layout, this.held)) this.layout = moved(this.layout, this.held)
      return
    }
    // On the way from one to the other nothing changes.
    if (out && far(box, x, y) > 30) return
    const upright = this.#about.upright()
    const here = upright ? y : x
    const zones = [...box.querySelectorAll<HTMLElement>('[data-zone]')]
    const near = zones.reduce((a, b) => (far(b, x, y) < far(a, x, y) ? b : a))
    const zone = near.dataset.zone as (typeof ZONES)[number]
    const middle = (el: Element) => { const r = el.getBoundingClientRect(); return upright ? r.top + r.height / 2 : r.left + r.width / 2 }
    const others = [...near.querySelectorAll<HTMLElement>('[data-id]')].filter((el) => el.dataset.id !== this.held)
    const at = others.filter((el) => middle(el) < here).length
    if (zoneOf(this.layout, this.held) !== zone || this.layout[zone].indexOf(this.held) !== at) this.layout = moved(this.layout, this.held, zone, at)
  }
  up = () => {
    if (this.held && this.layout) this.#about.save(this.layout)
    this.held = ''
    this.layout = null
  }
  add(id: string, zone: (typeof ZONES)[number]) {
    this.#about.save(moved(this.#copy(), id, zone, id === 'start' ? 0 : undefined))
  }
  remove(id: string) {
    this.#about.save(moved(this.#copy(), id))
  }
  keys(e: KeyboardEvent, id: string) {
    if (e.key === 'Delete' && this.#about.out) return this.remove(id)
    const by = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key] as 1 | -1 | undefined
    if (!by) return
    e.preventDefault()
    this.#about.save(stepped(this.#copy(), id, by))
  }
}
