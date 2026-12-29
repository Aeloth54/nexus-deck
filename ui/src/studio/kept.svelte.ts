// Settings that live apart from the pages: saved at every change, put back if they can't be, undone in the same list as the pages.
import { toast } from '../link.svelte'
import { tr } from '../tr'
import { merge } from './merge'
import type { Scene } from './scenes'
import { api, note, type Step } from './store.svelte'

interface About<T> {
  get: () => Promise<T>
  /** What the PC made of it, if it says so. */
  put: (all: T) => Promise<T | void>
  /** Something isn't undone without its place being seen. */
  show?: () => void
}

export class Kept<T> {
  now = $state<T | null>(null)
  /** Why it couldn't be read. */
  why = $state('')
  #about: About<T>
  /** As it is on the PC, and as it will be once the last one sent arrives. */
  #sure = ''
  #last = ''
  #busy = 0
  #turn: Promise<unknown> = Promise.resolve()
  constructor(about: About<T>) {
    this.#about = about
  }

  read = async () => {
    // What is being changed here counts more.
    if (this.#busy || (this.now && this.#text() !== this.#last)) return
    try {
      const now = await this.#about.get()
      if (!this.#busy && (!this.now || this.#text() === this.#last)) this.#know(now)
      this.why = ''
    } catch (e) {
      this.why = (e as Error).message
    }
  }
  #text = () => JSON.stringify($state.snapshot(this.now))
  #know(now: T) {
    const text = JSON.stringify(now)
    this.#sure = this.#last = text
    if (this.#text() !== text) this.now = now
  }
  /** What was changed until now has arrived. */
  settled = () => this.#turn

  /** To call after every change to `now`. */
  save = () => {
    const [before, after] = [this.#last, this.#text()]
    if (before === after) return
    this.#last = after
    const forget = note(this.#step(before, after))
    this.#busy++
    this.#turn = this.#turn.then(async () => {
      try {
        const made = await this.#about.put(JSON.parse(after))
        this.#sure = after
        if (made && this.#text() === after) this.#know(made)
      } catch (e) {
        forget()
        toast((e as Error).message)
        if (this.#last === after) this.#know(JSON.parse(this.#sure))
      } finally {
        this.#busy--
      }
    })
  }
  /** Only that change is undone: the rest may have changed elsewhere since. */
  #step = (from: string, to: string): Step => async () => {
    await this.#turn
    this.#busy++
    try {
      const there = await this.#about.get()
      const next = merge(JSON.parse(to), JSON.parse(from), there) as T
      const made = await this.#about.put(next)
      this.#know(made || next)
      this.#about.show?.()
      return this.#step(JSON.stringify(there), JSON.stringify(made || next))
    } finally {
      this.#busy--
    }
  }
}

export interface Ready { key: string; text: string }
/** One still to be filled is kept here, but not sent. */
const whole = (t: Ready) => !!t.key.trim() && !!t.text
export const texts = new Kept<Ready[]>({
  get: () => api('texts'),
  async put(all) {
    const sent = all.filter(whole)
    const saved = await api<Ready[]>('texts', 'PUT', sent)
    if (saved.length !== sent.length) return void toast(tr('Two texts have the same short word: only the first one works'))
    // Only the words change, or whoever is already in the next field would lose their place.
    let n = 0
    return all.map((t) => (whole(t) ? { ...t, key: saved[n++].key } : t))
  },
  show: () => (location.hash = 'tools/texts'),
})

export interface Sound { remember: boolean; hush: boolean; voices: string; quiet: string[]; to: number }
export const sound = new Kept<Sound>({
  get: () => api('sound'),
  put: async (s) => void (await api('sound', 'PUT', s)),
  show: () => (location.hash = 'audio'),
})

export const scenes = new Kept<Scene[]>({
  get: async () => (await api<{ scenes: Scene[] }>('scenes')).scenes,
  put: async (all) => void (await api('scenes', 'PUT', all)),
  show: () => (location.hash = 'scenes'),
})
