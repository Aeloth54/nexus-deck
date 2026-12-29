// The configuration the Studio is editing: it saves by itself and can be undone.
import { tr } from '../tr'
import { toast, type Page } from '../link.svelte'
import { merge } from './merge'

/** A button as it is in the file. Unknown fields stay as they were. */
export interface Btn {
  name: string
  icon: string
  elementType: string
  actionType: string
  actionValue: string
  x: number
  y: number
  w: number
  h: number
  [key: string]: any
}
export interface RawGrid {
  rows: number
  cols: number
  buttons: (Btn | null)[]
  [key: string]: any
}
export interface Config {
  active_page: string
  pages: Record<string, RawGrid>
  /** The order of the pages: the object's own isn't enough, names like "1" would always come first. */
  page_order?: string[]
  audio_categories: Record<string, { name: string; icon: string; targets: string }>
  [key: string]: any
}

class Studio {
  config = $state<Config | null>(null)
  views = $state<Page[]>([])
  page = $state('')
  /** Folder open in the editor: index in the page. */
  folder = $state<number | null>(null)
  /** The selected items. */
  picked = $state<number[]>([])
  saving = $state<'saved' | 'waiting' | 'failed'>('saved')
  undo = $state(0)
  redo = $state(0)
  /** Why the pages couldn't be read. */
  why = $state('')

  /** The selected item, when there is only one. */
  get selected() {
    return this.picked.length === 1 ? this.picked[0] : null
  }
  set selected(i: number | null) {
    this.picked = i === null ? [] : [i]
  }
}
export const studio = new Studio()

let revision = ''
/** The configuration on the PC, the one of `revision`. */
let base = ''
let last = ''
/** Undoes something that isn't in the configuration, and gives the step that does it again. */
export type Step = () => Promise<Step>
let undone: (string | Step)[] = []
let done: (string | Step)[] = []
/** The step on its way: the next one waits for it. */
let turn: Promise<unknown> = Promise.resolve()
let timer = 0
let running: Promise<void> | null = null

export async function api<T = any>(path: string, method = 'GET', body?: unknown): Promise<T> {
  const answer = await fetch(`/api/${path}`, {
    method,
    headers: body === undefined ? {} : { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  const value = await answer.json().catch(() => ({}))
  if (!answer.ok) throw Object.assign(new Error(value.error ?? tr('Nexus is not responding')), { code: answer.status })
  return value as T
}

/** For the buttons: shows the error and returns undefined. */
export async function attempt<T>(work: Promise<T>): Promise<T | undefined> {
  try {
    return await work
  } catch (e) {
    toast((e as Error).message)
  }
}

export async function load() {
  studio.why = ''
  const now = await api<{ config: Config; revision: string; views: Page[] }>('config')
  revision = now.revision
  base = last = JSON.stringify(now.config)
  studio.config = now.config
  studio.views = now.views
  if (!now.config.pages[studio.page]) go(now.config.pages[now.config.active_page] ? now.config.active_page : pageNames(now.config)[0])
  studio.saving = 'saved'
}

/** Has someone else saved (a restore, another window)? */
export async function refresh() {
  if (studio.saving !== 'saved') return
  const now = await api<{ revision: string }>('config').catch(() => null)
  if (now && now.revision !== revision && studio.saving === 'saved') {
    done = done.filter((s) => typeof s !== 'string')
    undone = undone.filter((s) => typeof s !== 'string')
    count()
    await load()
  }
}

export function go(page: string) {
  studio.page = page
  studio.folder = null
  studio.selected = null
}

/** The pages in order. */
export function pageNames(c = studio.config) {
  if (!c) return []
  return [...new Set([...(c.page_order ?? []).filter((n) => c.pages[n]), ...Object.keys(c.pages)])]
}

const count = () => ([studio.undo, studio.redo] = [done.length, undone.length])

function fresh() {
  if (done.length > 100) done.shift()
  undone = []
  count()
}

/** To call after a change to something else that can be undone. Gives what takes the step away, if it couldn't be saved. */
export function note(step: Step) {
  done.push(step)
  fresh()
  return () => {
    done = done.filter((s) => s !== step)
    count()
  }
}
/** Everything was put back as it was in a copy: undoing would write the old things over it. */
export function forget() {
  done = []
  undone = []
  count()
}

/** To call after every change to `studio.config`. */
export function commit() {
  const order = pageNames()
  if (JSON.stringify(order) !== JSON.stringify(studio.config!.page_order)) studio.config!.page_order = order
  const now = JSON.stringify(studio.config)
  if (now === last) return
  // Typing a name letter by letter is a single edit.
  if (studio.saving !== 'waiting') done.push(last)
  last = now
  fresh()
  schedule()
}

function schedule() {
  studio.saving = 'waiting'
  clearTimeout(timer)
  timer = window.setTimeout(save, 350)
}

/** Someone else saved while editing: start from their version and put the edits back on top. */
async function rebase() {
  const now = await api<{ config: Config; revision: string; views: Page[] }>('config')
  const old = JSON.parse(base)
  const over = <T,>(text: T) => (typeof text === 'string' ? JSON.stringify(merge(old, JSON.parse(text), now.config)) : text)
  // The undo steps too: otherwise they would remove the others' edits.
  done = done.map(over)
  undone = undone.map(over)
  last = over(last)
  base = JSON.stringify(now.config)
  revision = now.revision
  studio.views = now.views
  show(last)
}

async function save() {
  while (running) await running
  running = push()
  try {
    await running
  } finally {
    running = null
  }
}

async function push() {
  for (let tries = 3; ; tries--) {
    const sent = last
    try {
      const answer = await api<{ revision: string; views: Page[] }>('config', 'PUT', { config: JSON.parse(sent), revision })
      revision = answer.revision
      base = sent
      studio.views = answer.views
      if (last === sent) studio.saving = 'saved'
      return
    } catch (e) {
      const { code, message } = e as Error & { code?: number }
      if (code === 409 && tries) {
        try {
          await rebase()
          toast(tr('The pages were also changed elsewhere: the changes were merged'))
          continue
        } catch {
          // The edits stay here: the next save tries again.
        }
      }
      studio.saving = 'failed'
      return toast(message)
    }
  }
}

/** Waits until the file on the PC is the one seen here. */
export async function settled() {
  if (studio.saving === 'waiting') {
    clearTimeout(timer)
    await save()
  }
  return studio.saving === 'saved'
}

async function travel(back: boolean) {
  const step = (back ? done : undone).pop()
  if (!step) return
  let again: string | Step = last
  if (typeof step === 'string') {
    last = step
    show(step)
    schedule()
  } else {
    // If it doesn't work out, it can be tried again.
    again = (await attempt(step())) ?? step
    if (again === step) back = !back
  }
  ;(back ? undone : done).push(again)
  count()
}
/** Puts this version in the editor, dropping from the selection what is gone. */
function show(text: string) {
  studio.config = JSON.parse(text)
  if (!studio.config!.pages[studio.page]) go(pageNames()[0])
  if (studio.folder !== null && !studio.config!.pages[studio.page].buttons[studio.folder]?.folder) studio.folder = null
  studio.picked = studio.picked.filter((i) => grid()?.buttons[i])
}
export const undo = () => (turn = turn.then(() => travel(true)))
export const redo = () => (turn = turn.then(() => travel(false)))

/** The grid being edited: the page or the open folder. */
export function grid(): RawGrid | undefined {
  const page = studio.config?.pages[studio.page]
  return studio.folder === null ? page : page?.buttons[studio.folder]?.folder
}

export const selected = () => (studio.selected === null ? undefined : (grid()?.buttons[studio.selected] ?? undefined))

export function free(x: number, y: number, w: number, h: number, except?: number) {
  const g = grid()
  if (!g || x < 0 || y < 0 || x + w > g.cols || y + h > g.rows) return false
  return !g.buttons.some((b, i) => b && i !== except && x < b.x + (b.w || 1) && b.x < x + w && y < b.y + (b.h || 1) && b.y < y + h)
}

/** The rows or columns of a grid: a smaller one must not hide items. */
export function size(g: RawGrid, key: 'rows' | 'cols', wanted: number, most: number) {
  const [at, span] = key === 'rows' ? (['y', 'h'] as const) : (['x', 'w'] as const)
  const need = Math.max(1, ...g.buttons.filter((b) => b).map((b) => b![at] + (b![span] || 1)))
  if (wanted < need) toast(tr('There are items up to {0}: move them first', need))
  g[key] = Math.max(need, Math.min(most, Math.round(wanted) || 1))
  commit()
}

/** The first free place, also trying to shrink the item. */
function place(w: number, h: number) {
  const g = grid()!
  for (const [tw, th] of [[w, h], [Math.min(w, 2), 1], [1, 1]])
    for (let y = 0; y < g.rows; y++) for (let x = 0; x < g.cols; x++) if (free(x, y, tw, th)) return { x, y, w: tw, h: th }
}

export function add(element: Partial<Btn>, at?: { x: number; y: number }) {
  const g = grid()
  if (!g) return
  const { w = 1, h = 1 } = element
  let spot = at && free(at.x, at.y, w, h) ? { ...at, w, h } : at && free(at.x, at.y, 1, 1) ? { ...at, w: 1, h: 1 } : place(w, h)
  if (!spot) return toast(tr('No room left: add rows or columns'))
  g.buttons.push({ name: '', icon: 'fa-solid fa-circle', elementType: 'button', actionType: '', actionValue: '', showLabel: true, ...($state.snapshot(element) as Partial<Btn>), ...spot })
  studio.selected = g.buttons.length - 1
  commit()
}

/** The others keep their place in the list. */
export function take(g: RawGrid, which: number[]) {
  for (const i of which) g.buttons[i] = null
  while (g.buttons.length && g.buttons.at(-1) === null) g.buttons.pop()
}

export function remove(which = studio.picked) {
  const g = grid()
  if (!g || !which.some((i) => g.buttons[i])) return
  take(g, which)
  studio.picked = []
  commit()
}

/** A name no page has yet. */
export function freeName(wanted: string) {
  let name = wanted
  for (let n = 2; studio.config!.pages[name]; n++) name = `${wanted} ${n}`
  return name
}

export function copyPage(from: string) {
  const name = freeName(tr('{0} copy', from))
  studio.config!.pages[name] = $state.snapshot(studio.config!.pages[from])
  commit()
  go(name)
}

export function dropPage(name: string) {
  const c = studio.config!
  const others = pageNames().filter((n) => n !== name)
  const visible = others.find((n) => !c.pages[n].isHidden)
  if (!visible) return toast(tr('At least one visible page is needed'))
  delete c.pages[name]
  if (c.active_page === name) c.active_page = visible
  if (studio.page === name) go(others[0])
  commit()
  toast(tr('Page deleted. Ctrl+Z brings it back.'))
}

/** Renames a page and everything that opens it. */
export function rename(from: string, wanted: string) {
  const to = wanted.trim()
  const c = studio.config!
  if (!to || to === from) return
  if (c.pages[to]) return toast(tr('There is already a page with this name'))
  const follow = (value: any): any => {
    if (Array.isArray(value)) return value.map(follow)
    if (!value || typeof value !== 'object') return value
    const copy = Object.fromEntries(Object.entries(value).map(([k, v]) => [k, follow(v)]))
    if (copy.actionType === 'change_page' && copy.actionValue === from) copy.actionValue = to
    if (copy.type === 'change_page' && copy.value === from) copy.value = to
    return copy
  }
  c.page_order = pageNames().map((k) => (k === from ? to : k))
  const pages = Object.entries($state.snapshot(c.pages)).map(([k, v]) => [k === from ? to : k, follow(v)])
  c.pages = Object.fromEntries(pages)
  if (c.active_page === from) c.active_page = to
  const games = c.game_profiles
  if (games) {
    const profiles: any[] = games.version === 2 ? (games.profiles ?? []) : Object.values(games)
    for (const p of profiles) if (p && typeof p === 'object' && p.page === from) p.page = to
  }
  if (studio.page === from) studio.page = to
  commit()
}
