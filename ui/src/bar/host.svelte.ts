// The program that holds the bar (`crates/nexus-app/src/bar.rs`): windows, icons and the room for panels.
import { tr } from '../tr'
import { attempt, api } from '../studio/store.svelte'
import { onGlass } from '../theme.svelte'
import type { Tile } from './tiles'

export interface Task { id: number; title: string; path: string; exe: string; name: string; active: boolean; away: boolean; calls: boolean }
/** A window with its desktop; without one it's on all of them. */
export interface Spread extends Task { desk?: number; /** Its middle, in pixels of the screens. */ at: [number, number] }
/** All the screens together and each one, in pixels: x, y, width and height. */
export interface Wall { whole: Box; screens: { place: Box; scale: number; main: boolean }[] }
type Box = [number, number, number, number]
export interface Pin { name: string; path: string; exe: string }
export type Edge = 'top' | 'bottom' | 'left' | 'right'
/** An icon next to the clock. */
export interface TrayIcon { id: number; name: string; path: string; image: string }
export interface Notice { id: number; app: string; path: string; title: string; text: string; when: number }
export interface Program { name: string; path: string; exe: string }
/** Attached to the edge, off it, or off it with its three zones apart. */
export type Look = 'fixed' | 'floating' | 'pieces'
interface View {
  edge: Edge; look: Look
  /** The Start menu is only a search, in the middle of the screen. */
  search: boolean
  /** In the middle it's empty until something is written. */
  bare: boolean
  tiles: Tile[]
  start: string[]; center: string[]; end: string[]; pins: Pin[]; icons: string[]; city: string; tongue: string; tint?: boolean; words?: boolean; tasks: Task[]
  /** Whether the Start menu is on this bar. */
  menu: boolean
  /** It goes away until the mouse reaches its edge. */
  hide: boolean
  /** It shows what the physical faders move. */
  levels: boolean
  /** Only on one of the bars. */
  tray: TrayIcon[] | null
  /** Nothing if Windows doesn't let them be read. */
  notices: Notice[] | null
  speed: Speed
  /** The apps on the microphone or the camera. */
  using: Using[]
  desks: { names: string[]; now: number }
  /** What the apps draw on their icon, for each window. */
  marks: Record<number, { done: number; state: 'none' | 'busy' | 'going' | 'failed' | 'paused'; image: string }>
  /** Whether windows can go to another desktop. */
  sends: boolean
  /** Whether desktops can be given a name. */
  named: boolean
  /** What is dictated from here. `why`: why it stopped, in words. */
  voice: { stage: 'off' | 'opening' | 'on'; why: string | null }
}
export interface Using { name: string; path: string; microphone: boolean; camera: boolean }
export interface Speed { stage: 'never' | 'ping' | 'down' | 'up' | 'done' | 'busy' | 'failed'; ping: number | null; down: number | null; up: number | null; when: number }
export interface Found { name: string; path: string; folder: boolean }
export type Power = 'lock' | 'sleep' | 'restart' | 'shutdown' | 'signout' | 'hibernate' | 'switch' | 'update'
type Do = { t: 'toggle' | 'minimize' | 'close'; id: number } | { t: 'launch' | 'reveal' | 'uninstall'; path: string } | { t: 'shot'; film: boolean } | { t: 'take'; color: boolean } | { t: 'back' | 'dim' } | { t: 'studio'; page?: string } | { t: 'dictate'; on: boolean } | { t: 'mine'; place: [number, number, number, number] | null }
  | { t: 'hover'; id: number; on: boolean } | { t: 'show' | 'switched'; id: number } | { t: 'run'; text: string; admin: boolean }
  | { t: 'dismiss' | 'forget'; id: number | null } | { t: 'paste'; id: number } | { t: 'replace' | 'insert'; text: string }
  | { t: 'desk'; at: number } | { t: 'closedesk'; at: number; stays?: boolean } | { t: 'newdesk'; stays?: boolean } | { t: 'namedesk'; at: number; name: string } | { t: 'visit'; id: number }
  | { t: 'send'; ids: number[]; /** A new one. */ at: number | null; stays?: boolean; /** A point of another screen. */ to?: [number, number] } | { t: 'spread'; back: boolean } | { t: 'carry'; id: number; to: [number, number] } | { t: 'power'; what: Power }
  | { t: 'system'; id: number; what: 'restore' | 'move' | 'size' | 'minimize' | 'maximize' } | { t: 'kill' | 'speak'; id: number } | { t: 'night' | 'quiet'; on: boolean }
  | { t: 'project'; what: 'internal' | 'clone' | 'extend' | 'external' } | { t: 'windows'; what: 'captions' | 'cast' | 'emoji' | 'desktop' }

/** The Studio shows the same bar, but only to arrange it. */
const onBar = location.pathname.startsWith('/bar')
const tauri = onBar && (window as { __TAURI_INTERNALS__?: { invoke<T>(name: string, values?: object): Promise<T> } }).__TAURI_INTERNALS__
const ask = <T>(name: string, values?: object) => (tauri ? tauri.invoke<T>(name, values) : Promise.resolve(null))

export const bar = $state<View>({ edge: 'top', look: 'fixed', search: false, bare: false, tiles: [], marks: {}, start: [], center: [], end: [], pins: [], icons: [], city: '', tongue: '', tasks: [], menu: false, hide: false, levels: false, tray: null, notices: [], speed: { stage: 'never', ping: null, down: null, up: null, when: 0 }, using: [], desks: { names: [''], now: 0 }, sends: false, named: false, voice: { stage: 'off', why: null } })
Object.assign(window, { nexusBar: (piece: Partial<View>) => Object.assign(bar, piece) })
ask<Partial<View>[]>('bar_state').then((pieces) => pieces?.forEach((piece) => Object.assign(bar, piece)))

export const act = (what: Do) => void ask('bar_do', { what })
/** Where the open panels are: the rest of the window lets the mouse through. */
export const room = (panels: [number, number, number, number][]) => void ask('bar_open', { panels, glass: onGlass() })
/** Where the levels of the faders are; nothing when they go away. They are seen above a game too. */
export const hint = (place: [number, number, number, number] | null) => void ask('bar_hint', { place, glass: onGlass() })

export interface MenuItem { name: string; keys: string; line: boolean; main: boolean; on: boolean; off: boolean; items: MenuItem[]; /** What Windows calls it, in its own menus. */ verb?: string }
export type Touch = 'left' | 'twice' | 'middle' | 'right'
/** A click on an icon. Without items the app showed something of its own, now closed; `stay`: the user is still on the bar. */
export const askMenu = (id: number, touch: Touch) => ask<{ items: MenuItem[] | null; stay: boolean }>('bar_menu', { id, touch })
/** `false` if the item is no longer there. */
export const chooseMenu = (id: number, touch: Touch, path: [number, string][]) => ask<boolean>('bar_choose', { id, touch, path })

/** The menu that Windows has for a file, a folder or an app. `more`: with what it hides. */
export const shellMenu = (path: string, more: boolean) => ask<MenuItem[] | null>('bar_shell', { path, more })
export const chooseShell = (path: number[]) => ask<boolean>('bar_shell_choose', { path })
/** Nothing was chosen. */
export const closeShell = () => void ask('bar_shell', { path: null, more: false })
export const rename = (path: string, name: string) => ask<boolean>('bar_rename', { path, name })

/** The last files of an app and what it can do. */
export interface Jump { name: string; group: string; path: string; file: boolean }
export const jumps = async (path: string, window: number | null) => (await ask<Jump[]>('bar_jumps', { path, window })) ?? []
export const jump = (path: string, window: number | null, jump: Jump) => void ask('bar_jump', { path, window, jump })
export interface Lately { files: { name: string; path: string; when: number }[]; apps: string[] }
export const lately = () => ask<Lately>('bar_lately')
export interface User { name: string; image: string | null; hibernates: boolean; updates: boolean }
export const user = $state<{ now: User | null }>({ now: null })
export const readUser = () => void ask<User>('bar_user').then((now) => now && (user.now = now)).catch(() => {})
/** Not every PC hibernates, nor has an update that waits. */
export const canPower = (what: Power) => (what === 'hibernate' ? !!user.now?.hibernates : what === 'update' ? !!user.now?.updates : true)
/** What can be set in Windows, one by one. It's read once. */
let set: Promise<{ name: string; path: string }[]> | undefined
export const settings = () => (set ??= ask<{ name: string; path: string }[]>('bar_settings').then((all) => all ?? [], () => []))
export const readQuick = () => ask<{ night: boolean | null; quiet: boolean | null }>('bar_quick')
export interface Tongue { id: number; short: string; name: string; on: boolean }
export const tongues = async () => (await ask<Tongue[]>('bar_tongues')) ?? []

/** What can be seen of the bar; nothing means all its strip. */
/** `glass`: where Windows blurs what is behind, if the theme wants it. */
export const shape = (shapes: [number, number, number, number][], glass: [number, number, number, number][] = []) => void ask('bar_shape', { shapes, glass: onGlass() ? glass : [] })

export const icons = $state<Record<string, string | null>>({})
/** `again`: also if it was already asked for in vain. */
export function wantIcon(path: string, again = false) {
  if (again ? icons[path] : path in icons) return
  icons[path] = null
  const asked = onBar ? ask<string>('bar_icon', { path }) : api<{ icon: string | null }>(`bar/icon?path=${encodeURIComponent(path)}`).then((a) => a.icon)
  asked.then((icon) => (icons[path] = icon)).catch(() => {})
}

/** What uninstalling an app would remove. Nothing: Windows has to be asked. */
export const remover = (path: string) => ask<string>('bar_remover', { path })

export const programs = async () => (await ask<Program[]>('bar_apps')) ?? []

/** Files and folders by name, on every disk. A newer search makes the older ones return nothing. `ready`: every disk was read.
 * `used`: how many times each file was opened from here. */
export const find = async (text: string, used: [string, number][], only: 'all' | 'documents' | 'folders' | 'photos' = 'all') => (await ask<{ list: Found[]; ready: boolean }>('bar_find', { text, used, only })) ?? { list: [], ready: true }
/** The paths of the documents with these words inside. */
export const inside = async (text: string) => (await ask<string[]>('bar_inside', { text })) ?? []
export interface Known { kind: 'folder' | 'file' | 'program' | 'console' | 'address'; path: string }
/** Whether it's something for the Run box of Windows. */
export const known = (text: string) => ask<Known>('bar_known', { text })
/** The open windows of every screen. */
export const windows = async () => (await ask<Task[]>('bar_windows')) ?? []

/** Those of every desktop too. */
export const every = async () => (await ask<Spread[]>('bar_desks')) ?? []

/** The screens that the view of the desktops covers. */
export const wall = () => ask<Wall>('bar_wall')
/** The view is drawn: it can be seen. */
export const rise = () => ask('bar_rise', { glass: onGlass() })

/** Windows to draw small and alive, and where. Those left out go away. */
export const live = (views: [number, [number, number, number, number]][]) => void ask('bar_live', { views })
export interface Clip { id: number; when: number; text: string | null; image: string | null }
/** What was copied, from the newest. */
export const clips = async () => (await ask<Clip[]>('bar_clips')) ?? []
/** The name of a desktop, or its number. */
export const deskName = (at: number) => bar.desks.names[at] || tr('Desktop {0}', `${at + 1}`)

export interface Link { kind: 'wire' | 'wifi' | 'none'; name: string }
export interface Network { name: string; bars: number; secured: boolean; on: boolean; ghz: string }
export interface Vpn { name: string; on: boolean }
export type Trouble = 'missing' | 'denied' | 'gone' | 'password' | 'failed'
export interface Net { networks: Network[]; trouble: Trouble | null; vpns: Vpn[] }
export const link = $state<Link>({ kind: 'wire', name: '' })
export const readLink = () => void ask<Link>('bar_link').then((now) => now && Object.assign(link, now)).catch(() => {})
export const look = () => ask<Net>('bar_net')
/** Without a name it leaves the network in use. Without a password it uses the one Windows remembers. */
export const joinWifi = (name: string | null, password: string | null) => ask<Trouble>('bar_wifi', { name, password })
/** Returns the number of the error of Windows. */
export const setVpn = (name: string, on: boolean) => ask<number>('bar_vpn', { name, on })
export const radio = (what: 'wifi' | 'bluetooth') => ask('bar_radio', { what })
export const speedTest = () => void ask('bar_speed')

/** `reset` and `seen`: seconds since 1970. */
export interface Limit { name: string; used: number; reset: number | null }
export interface Plan { limits: Limit[]; seen: number }
export interface Ai { claude: Plan | null; link: 'missing' | 'reading' | 'on' | 'failed'; line: boolean; antigravity: Plan | null }
export const ai = $state<{ now: Ai | null }>({ now: null })
export const readAi = () => void ask<Ai>('bar_ai').then((now) => now && (ai.now = now)).catch(() => {})
/** The status line that Nexus once added to Claude Code. */
export const removeLine = () => ask('bar_claude')

/** An app on the bar: pinned, open, or both. */
export interface App { path: string; name: string; exe?: string; pin: Pin | null; tasks: Task[] }
const low = (path: string) => path.toLowerCase()
const file = (path: string) => low(path).split('\\').at(-1)!
export function apps(): App[] {
  const list: App[] = bar.pins.map((pin) => ({ path: pin.path, name: pin.name, pin, tasks: [] }))
  for (const task of bar.tasks) {
    const its = list.find((a) => low(a.path) === low(task.path)) ?? list.find((a) => a.pin?.exe && a.pin.exe === task.exe)
      // Some open inside another program, such as those of the Control Panel.
      ?? list.find((a) => a.pin && !a.pin.exe && a.name === task.title)
    if (its) its.tasks.push(task)
    else list.push({ path: task.path, name: task.name, pin: null, tasks: [task] })
  }
  return list
}
export function togglePin(app: App) {
  const exe = app.exe ?? app.tasks[0]?.exe ?? file(app.path)
  const pins = app.pin ? bar.pins.filter((p) => p.path !== app.pin!.path) : [...bar.pins, { name: app.name, path: app.path, exe: exe.endsWith('.exe') ? exe : '' }]
  // Nexus saves it and tells every bar.
  attempt(api('bar/pins', 'PUT', pins))
}
/** The pinned apps in a new order. */
export function orderPins(paths: string[]) {
  bar.pins = [...bar.pins].sort((a, b) => paths.indexOf(a.path) - paths.indexOf(b.path))
  attempt(api('bar/pins', 'PUT', $state.snapshot(bar.pins)))
}
export async function saveTiles(tiles: Tile[]) {
  bar.tiles = tiles
  const now = await attempt(api<{ bar: object }>('bar'))
  if (now) attempt(api('bar', 'PUT', { ...now.bar, tiles }))
}
/** Those chosen up to 0.1.80 may have the text of the icon instead of its app. */
const isIt = (icon: TrayIcon) => (path: string) => path === icon.path || path === low(icon.name)
/** Always visible, and not only in the panel. */
export const kept = (icon: TrayIcon) => bar.icons.some(isIt(icon))
export function toggleIcon(icon: TrayIcon) {
  const icons = kept(icon) ? bar.icons.filter((p) => !isIt(icon)(p)) : [...bar.icons, icon.path]
  attempt(api('bar/icons', 'PUT', icons))
}
