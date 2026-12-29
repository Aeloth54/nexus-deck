// The game profiles: what happens when a game starts and when it closes.
import { pc } from '../link.svelte'
import { locale, tr } from '../tr'
import { actions, systems } from './catalog'
import { house, refresh } from './home.svelte'
import { api, commit, studio } from './store.svelte'

export interface Step { type: string; value: string; delay?: number; [k: string]: any }
export interface Profile { id: string; name: string; page: string; games: string[]; on_start: Step[]; on_end: Step[]; [k: string]: any }
interface Saved { version: 2; games: Record<string, { title: string }>; profiles: Profile[] }
export interface Title { exe: string; title: string; cover: boolean; steam: boolean }
export type Moment = 'on_start' | 'on_end'
export const moments: [Moment, string][] = [['on_start', tr('When the game starts')], ['on_end', tr('When the game closes')]]

const blank = (id: string, name: string): Profile => ({ id, name, page: '', games: [], on_start: [], on_end: [] })

/** The old format had one profile per game. */
function convert(saved: any): Saved {
  if (saved?.version === 2) return saved
  const old = Object.entries<any>(saved ?? {}).filter(([, v]) => v && typeof v === 'object')
  return {
    version: 2,
    games: Object.fromEntries(old.map(([exe, v]) => [exe.toLowerCase(), { title: v.title ?? exe }])),
    profiles: old.map(([exe, v]) => ({ ...blank(exe, v.title ?? exe), ...v, id: exe, name: v.title ?? exe, games: [exe.toLowerCase()] })),
  }
}
const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase()

const saved = $derived(convert(studio.config?.game_profiles))
const list = $derived.by(() => {
  const all = saved.profiles ?? []
  const first = all.find((p) => p.id === 'default') ?? blank('default', tr('Default'))
  return [first, ...all.filter((p) => p.id !== 'default')]
})
/** The default one always comes first. */
export const profiles = () => list
export const nameOf = (p: Profile) => (p.id === 'default' ? tr('Default') : p.name || tr('Unnamed'))
export const profileOf = (exe: string) => list.find((p) => p.games?.some((g) => same(g, exe))) ?? list[0]

/** The real data, ready to edit. */
function open(): Saved {
  const c = studio.config!
  if (c.game_profiles?.version !== 2) c.game_profiles = convert($state.snapshot(c.game_profiles))
  const s = c.game_profiles as Saved
  s.games ??= {}
  s.profiles ??= []
  if (!s.profiles.some((p) => p.id === 'default')) s.profiles.unshift(blank('default', tr('Default')))
  return c.game_profiles as Saved
}
export function edit(id: string, change: (p: Profile) => void) {
  const p = open().profiles.find((p) => p.id === id)
  if (!p) return
  p.on_start ??= []
  p.on_end ??= []
  change(p)
  commit()
}

export const steam = $state({ games: null as { exe: string; title: string; cover: boolean }[] | null, why: '' })
export function look() {
  steam.why = ''
  api('games').then((g) => (steam.games = g), (e) => (steam.why = e.message))
}
/** Those from Steam, those added by hand and those left in a profile. */
const games = $derived.by(() => {
  const all = new Map<string, Title>()
  for (const g of steam.games ?? []) all.set(g.exe, { ...g, steam: true })
  const more = [...Object.entries(saved.games ?? {}).map(([exe, g]) => [exe, g?.title] as const), ...list.flatMap((p) => (p.games ?? []).map((exe) => [exe, ''] as const))]
  for (const [name, title] of more) {
    const exe = name.toLowerCase()
    if (!all.has(exe)) all.set(exe, { exe, title: title || name, cover: false, steam: false })
  }
  return [...all.values()].sort((a, b) => a.title.localeCompare(b.title, locale, { numeric: true }))
})
export const titles = () => games
export const cover = (exe: string) => `/api/games/cover?exe=${encodeURIComponent(exe)}`

/** A game is in one profile only; without one of its own the default counts. */
export function assign(game: { exe: string; title: string }, id: string) {
  const s = open()
  for (const p of s.profiles) p.games = (p.games ?? []).filter((g) => !same(g, game.exe))
  if (id !== 'default') s.profiles.find((p) => p.id === id)?.games.push(game.exe)
  s.games[game.exe] = { ...s.games[game.exe], title: game.title }
  commit()
}
export function forget(exe: string) {
  const s = open()
  for (const p of s.profiles) p.games = (p.games ?? []).filter((g) => !same(g, exe))
  for (const key of Object.keys(s.games)) if (same(key, exe)) delete s.games[key]
  commit()
}
function free(name: string) {
  const used = list.map((p) => nameOf(p).toLowerCase())
  let next = name
  for (let n = 2; used.includes(next.toLowerCase()); n++) next = `${name} ${n}`
  return next
}
/** Starts from another profile, or empty. Returns the id. */
export function create(name: string, from?: Profile) {
  const id = crypto.randomUUID()
  const copy = from ? $state.snapshot(from) : blank(id, '')
  open().profiles.push({ ...copy, id, name: free(name), games: [] } as Profile)
  commit()
  return id
}
export function drop(id: string) {
  const s = open()
  s.profiles = s.profiles.filter((p) => p.id !== id)
  commit()
}

// --- The actions in one line
const walls = $state({ sets: [] as { id: string; name: string }[] })
/** The names needed to describe the actions. */
export function names() {
  const steps = list.flatMap((p) => [...(p.on_start ?? []), ...(p.on_end ?? [])])
  if (steps.some((s) => s.type === 'home_assistant') && !house.ready) refresh()
  if (steps.some((s) => s.type === 'wallpapers')) api('screens').then((s) => (walls.sets = s.settings.sets), () => {})
}
const icons: Record<string, string> = {
  exe: 'window-maximize', url: 'globe', open_folder: 'folder', keys: 'keyboard', game_keys: 'gamepad', type_text: 'pen', system: 'desktop',
  wallpapers: 'image', change_page: 'table-cells-large', home_assistant: 'house', obs: 'video', cycle_audio_device: 'headphones', cmd: 'terminal', powershell: 'terminal',
  scene: 'clapperboard', sequence: 'list-ol', action_chain: 'list-ol',
}
export const iconOf = (s: Step) => `fa-solid fa-${icons[s.type] ?? 'bolt'}`
export function describe(s: Step): string {
  const v = s.value ?? ''
  const file = v.split(/[\\/]/).filter(Boolean).at(-1)?.replace(/\.(exe|lnk)$/i, '') ?? ''
  const plain = actions.find(([a]) => a === s.type)?.[1] ?? s.type
  if (s.type === 'cycle_audio_device') return plain
  if (!v) return s.type ? tr('{0}, to complete', plain) : tr('To choose')
  if (s.type === 'exe') return tr('Open {0}', v.startsWith('steam://') ? tr('a Steam game') : file)
  if (s.type === 'url') return tr('Open {0}', v)
  if (s.type === 'open_folder') return tr('Open the folder {0}', file)
  if (s.type === 'keys' || s.type === 'game_keys') return tr('Press {0}', v)
  if (s.type === 'type_text') return tr('Type “{0}”', v)
  if (s.type === 'system') return systems.find(([k]) => k === v)?.[1] ?? v
  if (s.type === 'change_page') return tr('Go to {0}', v)
  if (s.type === 'wallpapers') return v === 'next' ? tr('Wallpapers: next pictures') : tr('Wallpapers: {0}', walls.sets.find((w) => w.id === v)?.name ?? tr('a group'))
  if (s.type === 'scene') return tr('Scene: {0}', pc.scenes.list.find((n) => n.id === v)?.name ?? tr('one that no longer exists'))
  if (s.type === 'home_assistant') return house.list.find((e) => e.id === v)?.name ?? v
  return `${plain}: ${v}`
}
