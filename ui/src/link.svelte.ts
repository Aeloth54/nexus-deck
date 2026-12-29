// Connection with the PC: it recovers by itself and keeps the state the widgets read.
import type { Event } from './agenda'
import { tr } from './tr'
import { hmac } from './hmac'
import { receive, type Theme } from './theme.svelte'

export interface Grid {
  rows: number
  cols: number
  items: Item[]
}
export interface Item {
  i: number
  x: number
  y: number
  w: number
  h: number
  kind: string
  name: string
  icon: string
  label: boolean
  scale: number
  color?: string
  target?: string
  /** Mute button: the channel whose state it shows. */
  mutes?: string
  /** Batteries not to show here. */
  hide?: string[]
  folder?: Grid
  /** Executable of the app tied to the button. */
  app?: string
  /** The scene it starts. */
  scene?: string
  /** Home Assistant entity or OBS command whose state is shown. */
  entity?: string
  /** Without the state text. */
  quiet?: boolean
  /** Without even the dot. */
  silent?: boolean
  /** Shows the camera's video. */
  camera?: boolean
  onColor?: string
  obs?: string
  shows?: 'bin' | 'close' | 'play' | 'like' | 'wifi' | 'bluetooth'
  onIcon?: string
  onName?: string
  /** Two-action button: who keeps its state and how it looks before the second one. */
  alt?: string
  altIcon?: string
  altName?: string
  hold?: boolean
  /** Dictation with the microphone of the phone. */
  byPhone?: boolean
}
export interface Game {
  title: string
  profile: string
  cover: string | null
  /** How many milliseconds it's been open. */
  elapsed: number
}
export interface Page extends Grid {
  name: string
  /** It's not among the tabs: a game, an app or a button opens it. */
  hidden: boolean
  bar: { kind: string; label: boolean; secs: boolean; city?: string }[]
  background?: { color: string | null; image: string | null; dim: number }
}
export interface Weather {
  temperature: number
  min: number | null
  max: number | null
  text: string
  icon: string
  hours: { time: string; temperature: number; icon: string; rain: number | null }[]
  days: { date: string; min: number; max: number; text: string; icon: string; rain: number | null }[]
}
export interface PrinterState {
  phase: 'off' | 'denied' | 'starting' | 'idle' | 'printing' | 'paused' | 'done' | 'cancelled' | 'failed'
  percent: number | null
  /** Estimated minutes to the end. */
  left: number | null
  file: string
}
export interface EntityState {
  id: string
  text: string
  on: boolean
  /** Reachable. */
  ok: boolean
  /** Holding it opens the controls. */
  panel?: boolean
  color?: number[]
  /** Address of a camera's video. */
  live?: string
}
interface Pick { value: string; label: string; icon?: string; on?: boolean }
export type Control = { key: string; label: string } & (
  | { kind: 'slider'; value: number | null; min: number; max: number; step: number; unit: string }
  | { kind: 'choice'; value: string | null; options: Pick[] }
  | { kind: 'buttons'; options: Pick[] }
  | { kind: 'color'; value: number[] | null }
)
export interface Panel { entity: string; name: string; text: string; risky: boolean; controls: Control[] }
export type Source = { from: 'spotify'; tab: 'tracks' | 'albums' | 'playlists' } | { from: 'walls'; wall: number } | { from: 'groups' } | { from: 'agenda' }
/** The wallpaper groups, with the photos of one of them. */
export interface Groups {
  sets: { id: string; name: string }[]
  set: string
  shape: number
  screens: { name: string; w: number; h: number; image: string | null }[]
  screen: number
  photos: string[]
  now: number | null
}
export interface ListItem {
  name: string
  detail: string
  image: string | null
}
export interface Stats {
  cpu: number | null
  ram: number | null
  gpu: number | null
  gpu_temp: number | null
}
export interface Media {
  title: string
  artist: string
  playing: boolean
  cover: string | null
  accent: string | null
  second: string | null
  /** Position and duration in milliseconds. */
  time: [number, number] | null
}
export interface Lyrics {
  title: string
  artist: string
  /** When each line starts, in milliseconds. */
  lines: [number, string][]
  timed: boolean
}
export interface Battery {
  id: string
  name: string
  icon: string
  level: number
  charging: boolean
}
/** The PC's screens with the wallpaper group in use, in millimeters. */
export interface Desktop {
  set: string | null
  w: number
  h: number
  screens: { x: number; y: number; w: number; h: number; image: string | null; span: boolean }[]
}
export interface Wall {
  total: number
  index: number
  image: string | null
}
export interface Choice {
  id: string
  name: string
  icon: string
}
export interface Volume {
  /** null = not known yet */
  level: number | null
  muted: boolean
  /** There is a running app (or a device) to adjust. */
  active: boolean
  /** A gate: before moving it wants a confirmation. */
  ask?: boolean
}
export interface Faders {
  link: 'off' | 'missing' | 'busy' | 'connected'
  firmware: string
  calibrating: boolean
  /** Version of the firmware inside Nexus and last upload. */
  bundled: string
  flash: { percent: number; done: boolean; error: string | null } | null
  /** From the left. */
  faders: { target: string; v: number | null }[]
  /** The board is the other way round. */
  flipped: boolean
  choices: Choice[]
}
type FromPc =
  | { t: 'layout'; n: number; active: string; files?: string; pages: Page[] }
  | { t: 'vol'; id: string; v: number | null; m: boolean; on: boolean; ask?: boolean }
  | { t: 'volgone'; id: string }
  | { t: 'audio'; output: string | null; mic: string | null; outputs?: [string, string][] }
  | { t: 'city'; name: string }
  | ({ t: 'faders' } & Faders)
  | { t: 'mixer'; faders: (Choice | null)[] }
  | ({ t: 'stats' } & Stats)
  | { t: 'sensors'; list: Record<string, [number, 'Temperature' | 'Fan' | 'Control']> }
  | { t: 'media'; media: Media | null }
  | { t: 'batteries'; list: Battery[] }
  | ({ t: 'wall'; id: string } & Wall)
  | ({ t: 'desktop' } & Desktop)
  | { t: 'now'; running: string[]; alts: string[]; page: string | null; game: Game | null }
  | { t: 'bin'; n: number | null }
  | { t: 'radios'; wifi: boolean | null; bluetooth: boolean | null }
  | { t: 'confirm'; page: string; i: number; sub?: number; hold: boolean }
  | { t: 'go'; page: string }
  | { t: 'home'; list: EntityState[] }
  | ({ t: 'panel' } & Panel)
  | { t: 'obs'; on: string[] }
  | { t: 'weather'; list: Record<string, Weather> }
  | { t: 'agenda'; list: Event[] }
  | { t: 'printers'; list: Record<string, PrinterState> }
  | { t: 'spotify'; on: boolean; liked: boolean | null }
  | ({ t: 'list'; items: ListItem[] } & Exclude<Source, { from: 'groups' | 'agenda' }>)
  | ({ t: 'groups' } & Groups)
  | { t: 'openspotify' }
  | { t: 'parcel'; id: string; what: { kind: 'text' | 'link'; text: string } | { kind: 'file'; name: string; size: number } }
  | { t: 'heard'; n: number }
  | ({ t: 'answer'; n: number } & Reply)
  | { t: 'screen'; on: boolean }
  | ({ t: 'theme' } & Theme)
  | { t: 'rest'; on: boolean; tint: boolean }
  | { t: 'lyrics'; song: Lyrics | null }
  | { t: 'hours'; today: { minutes: number; top: [string, number][] } | null }
  | ({ t: 'power' } & Power)
  | { t: 'scenes'; list: SceneName[]; run: Run }
  | { t: 'say'; text: string }
  | { t: 'error'; text: string }
  | { t: 'build'; build: string }
  | { t: 'waiting'; code: string }
  | { t: 'prove'; nonce: string }
  | { t: 'key'; key: string }
  | { t: 'pairing'; list: PhoneRequest[] }
  | { t: 'denied' | 'alive' }

/** A piece of the answer of an AI, or how it ended. */
export interface Reply { text?: string; doing?: 'web' | 'pc'; error?: string; done?: boolean }

export interface SceneName { id: string; name: string; icon: string }
/** The last scene started. On the phone without its steps. */
export interface Run extends SceneName {
  steps: { kind: 'window' | 'audio' | 'lights' | 'walls' | 'page' | 'home'; name: string; path: string; stage: 'waiting' | 'opening' | 'done' | 'missing' | 'stuck' | 'failed' }[]
  busy: boolean
  back: boolean
}
export interface Power {
  /** Until when the PC stays awake, in milliseconds since 1970; 0: always. */
  awake: number | null
  screens: { id: string; name: string; off: boolean; black: boolean }[]
}

export interface PhoneRequest {
  id: number
  ip: string
  code: string
}

export const pc = $state({
  status: 'connecting' as 'connecting' | 'ready' | 'denied',
  /** New phone: the code to compare with the one in the Studio. */
  code: '',
  /** In the Studio: the phones asking to come in. */
  requests: [] as PhoneRequest[],
  /** To add to the addresses of personal icons and backgrounds. */
  files: '',
  pages: [] as Page[],
  start: 0,
  volumes: {} as Record<string, Volume>,
  output: null as string | null,
  /** Id and name: only in the Studio and on the bar. */
  outputs: [] as [string, string][],
  mic: null as string | null,
  faders: null as Faders | null,
  /** One channel per fader; null = free. */
  mixer: [] as (Choice | null)[],
  /** Temperatures and fans shown by some widget. */
  sensors: {} as Record<string, [number, 'Temperature' | 'Fan' | 'Control']>,
  stats: { cpu: null, ram: null, gpu: null, gpu_temp: null } as Stats,
  media: null as Media | null,
  /** When the position of the track arrived, by the phone's clock. */
  mediaAt: 0,
  lyrics: null as Lyrics | null,
  /** The time spent at the PC today, if it's measured. */
  hours: null as { minutes: number; top: [string, number][] } | null,
  /** The deck takes the colors of the music. */
  tint: false,
  batteries: [] as Battery[],
  walls: {} as Record<string, Wall>,
  desktop: null as Desktop | null,
  groups: null as Groups | null,
  /** Apps of the buttons running now. */
  running: [] as string[],
  /** Two-action buttons waiting for the second one. */
  alts: [] as string[],
  game: null as Game | null,
  /** When the game started, by the phone's clock. */
  gameSince: 0,
  /** The page the PC wants to show for a game or an app. */
  auto: null as string | null,
  /** Page asked for by a button; `n` changes even if the page is the same. */
  go: { page: '', n: 0 },
  bin: null as number | null,
  /** null = the PC doesn't have it, or it isn't known yet. */
  radios: { wifi: null as boolean | null, bluetooth: null as boolean | null },
  home: {} as Record<string, EntityState>,
  /** Item of the home whose controls are open, and the controls. */
  panelFor: null as string | null,
  panel: null as Panel | null,
  /** Camera open full screen. */
  cameraFor: null as string | null,
  /** OBS commands of the buttons that are active now. */
  obs: [] as string[],
  weather: {} as Record<string, Weather>,
  /** Of the weather, where no other one is chosen. */
  city: '',
  /** Of every connected calendar, in order. */
  events: [] as Event[],
  printers: {} as Record<string, PrinterState>,
  spotify: false,
  /** Is the current track among the favorites? null = not known. */
  liked: null as boolean | null,
  /** The panel to choose from and what it contains; null = on its way. */
  picker: null as Source | null,
  list: null as ListItem[] | null,
  /** The button waiting for the second tap. */
  confirm: '',
  /** The slider waiting for the second tap, and the chosen value. */
  sure: null as { id: string; v: number } | null,
  /** Only in the Studio and on the bar. */
  power: { awake: null, screens: [] } as Power,
  scenes: { list: [], run: { id: '', name: '', icon: '', steps: [], busy: false, back: false } } as { list: SceneName[]; run: Run },
  /** The screens of the PC are off, and this one is dark with them. */
  resting: false,
  toast: '',
})

/** What the page can ask the app on the phone (`android/`, `MainActivity.Bridge`). */
interface PhoneApp {
  screen(on: boolean): void
  // Missing up to 0.8: the page goes black by itself.
  rest?(on: boolean): void
  // Missing in the apps up to 0.5.2, which left the key to the page.
  device?(): string
  name?(): string
  enter?(nonce: string): string
  key?(key: string): void
  language?(language: string): void
  // From 0.12.
  listen?(language: string): void
  hush?(enough: boolean): void
  // From 0.13.
  dictate?(language: string): void
  // From 0.14.
  take?(what: string): void
}
export const phoneApp = (window as { NexusApp?: PhoneApp }).NexusApp

/** The name of this device: it stays the same even if its address changes. */
function device() {
  if (phoneApp?.device) return phoneApp.device()
  let id = localStorage.getItem('nexus-device')
  if (!id) {
    id = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, '0')).join('')
    localStorage.setItem('nexus-device', id)
  }
  return id
}

/** Proves that this phone has the key, without sending it. */
function enter(nonce: string) {
  if (phoneApp?.enter) return phoneApp.enter(nonce)
  const key = localStorage.getItem('nexus-key')
  return key ? hmac(key, `enter:${nonce}`) : ''
}

/** An Android phone never approved, outside the app: it can choose to install it. */
export const stranger = () =>
  !phoneApp && /Android/.test(navigator.userAgent) && !localStorage.getItem('nexus-key')

let socket: WebSocket | undefined
let silence = 0
let retry = 500
let build = ''
/** The pages on screen: a tap counts only for those. */
let layout: number | undefined
let toastTimer = 0
let confirmTimer = 0

export const tapId = (page: string, i: number, sub?: number) => `${page}/${i}/${sub ?? ''}`

export function toast(text: string) {
  pc.toast = text
  clearTimeout(toastTimer)
  toastTimer = window.setTimeout(() => (pc.toast = ''), 2200)
}

function heard() {
  clearTimeout(silence)
  // The PC gives a sign every 5 s: after 12 of silence the Wi-Fi is down even if the socket doesn't
  // know.
  silence = window.setTimeout(() => socket?.close(), 12_000)
}

/** `studio`: the screen on the PC, which can also change the faders. */
export function connect(studio = false) {
  phoneApp?.language?.(document.documentElement.lang)
  const ws = new WebSocket(`ws://${location.host}/ws`)
  socket = ws
  ws.onopen = () => {
    ws.send(JSON.stringify({ t: 'hello', studio, device: device(), app: !!phoneApp, takes: !!phoneApp?.take, name: phoneApp?.name?.() ?? 'Browser' }))
    heard()
  }
  ws.onmessage = (event) => {
    heard()
    const m = JSON.parse(event.data) as FromPc
    if (m.t === 'build') {
      // Nexus was updated while the page was open.
      if (build && build !== m.build) return location.reload()
      build = m.build
    } else if (m.t === 'vol') {
      // While the finger drags it's in charge: the PC's value is already old.
      const level = pc.volumes[m.id] && (dragging.has(m.id) || pc.sure?.id === m.id) ? pc.volumes[m.id].level : m.v
      pc.volumes[m.id] = { level, muted: m.m, active: m.on, ask: m.ask }
      if (m.ask) real[m.id] = m.v
    } else if (m.t === 'volgone') {
      delete pc.volumes[m.id]
    } else if (m.t === 'audio') {
      pc.output = m.output
      pc.outputs = m.outputs ?? []
      pc.mic = m.mic
    } else if (m.t === 'faders') {
      pc.faders = m
    } else if (m.t === 'mixer') {
      pc.mixer = m.faders
    } else if (m.t === 'stats') {
      pc.stats = m
    } else if (m.t === 'media') {
      pc.media = m.media
      pc.mediaAt = Date.now()
    } else if (m.t === 'batteries') {
      pc.batteries = m.list
    } else if (m.t === 'desktop') {
      pc.desktop = m
    } else if (m.t === 'wall') {
      pc.walls[m.id] = m
    } else if (m.t === 'layout') {
      layout = m.n
      pc.files = m.files ? `?s=${m.files}` : ''
      const same = JSON.stringify(m.pages) === JSON.stringify(pc.pages)
      if (!same) {
        pc.pages = m.pages
        pc.start = Math.max(0, m.pages.findIndex((p) => p.name === m.active))
      }
      pc.status = 'ready'
      // After an interruption the PC no longer knows what is open.
      if (pc.panelFor) send({ t: 'panel', entity: pc.panelFor })
      pc.code = ''
      retry = 500
    } else if (m.t === 'now') {
      pc.running = m.running
      pc.alts = m.alts
      pc.game = m.game
      if (m.game) pc.gameSince = Date.now() - m.game.elapsed
      pc.auto = m.page
    } else if (m.t === 'bin') {
      pc.bin = m.n
    } else if (m.t === 'radios') {
      pc.radios = m
    } else if (m.t === 'confirm') {
      pc.confirm = tapId(m.page, m.i, m.sub)
      clearTimeout(confirmTimer)
      confirmTimer = window.setTimeout(() => (pc.confirm = ''), 3000)
    } else if (m.t === 'parcel') {
      phoneApp?.take?.(JSON.stringify({ ...m.what, id: m.id }))
      send({ t: 'got', id: m.id })
    } else if (m.t === 'go') {
      pc.go = { page: m.page, n: pc.go.n + 1 }
    } else if (m.t === 'home') {
      pc.home = Object.fromEntries(m.list.map((e) => [e.id, e]))
    } else if (m.t === 'sensors') {
      pc.sensors = m.list
    } else if (m.t === 'panel') {
      pc.panel = m
    } else if (m.t === 'obs') {
      pc.obs = m.on
    } else if (m.t === 'theme') {
      receive(m)
    } else if (m.t === 'city') {
      pc.city = m.name
    } else if (m.t === 'weather') {
      pc.weather = m.list
    } else if (m.t === 'agenda') {
      pc.events = m.list
    } else if (m.t === 'printers') {
      pc.printers = m.list
    } else if (m.t === 'spotify') {
      pc.spotify = m.on
      pc.liked = m.liked
    } else if (m.t === 'list') {
      // A slow answer for a tab already changed doesn't count.
      if (JSON.stringify(wanted) === JSON.stringify(m.from === 'walls' ? { from: m.from, wall: m.wall } : { from: m.from, tab: m.tab })) pc.list = m.items
    } else if (m.t === 'groups') {
      // As above: only what is being looked at now.
      if ((group.set ?? m.set) === m.set && (group.screen ?? m.screen) === m.screen) pc.groups = m
    } else if (m.t === 'screen') {
      phoneApp?.screen(m.on)
    } else if (m.t === 'power') {
      pc.power = m
    } else if (m.t === 'scenes') {
      pc.scenes = m
    } else if (m.t === 'hours') {
      pc.hours = m.today
    } else if (m.t === 'lyrics') {
      pc.lyrics = m.song
    } else if (m.t === 'rest') {
      pc.tint = m.tint
      if (phoneApp?.rest) phoneApp.rest(m.on)
      else pc.resting = m.on
    } else if (m.t === 'answer') {
      talking.reply?.(m.n, m)
    } else if (m.t === 'heard') {
      dictating.heard?.(m.n, m)
    } else if (m.t === 'openspotify') {
      pc.picker = { from: 'spotify', tab: 'tracks' }
    } else if (m.t === 'say') {
      toast(m.text)
    } else if (m.t === 'error') {
      toast(m.text)
    } else if (m.t === 'waiting') {
      pc.code = m.code
    } else if (m.t === 'key') {
      if (phoneApp?.key) phoneApp.key(m.key)
      else localStorage.setItem('nexus-key', m.key)
      retry = 100
    } else if (m.t === 'prove') {
      ws.send(JSON.stringify({ t: 'proof', mac: enter(m.nonce) }))
    } else if (m.t === 'pairing') {
      pc.requests = m.list
    } else if (m.t === 'denied') {
      pc.status = 'denied'
    }
  }
  ws.onclose = () => {
    clearTimeout(silence)
    pc.code = ''
    talking.lost?.()
    dictating.lost?.()
    // After a refusal it's asked again only by hand, so as not to pester whoever is at the PC.
    if (pc.status === 'denied') return
    pc.status = 'connecting'
    window.setTimeout(() => connect(studio), retry)
    retry = Math.min(retry * 2, 3000)
  }
}

/** Who follows what the PC hears (`dictate.svelte.ts`). */
export const dictating: { heard?: (n: number, now: object) => void; lost?: () => void } = {}
/** Who follows the answers of the AI (`speech.svelte.ts`). */
export const talking: { reply?: (n: number, piece: Reply) => void; lost?: () => void } = {}

export function send(message: object) {
  if (socket?.readyState === WebSocket.OPEN) return socket.send(JSON.stringify(message)), true
  toast(tr('PC not connected'))
  return false
}

/** `sub`: the item tapped inside folder `i`. */
export const press = (page: string, i: number, sub?: number, hold = false) => send({ t: 'press', page, i, sub, hold, layout })
export const media = (c: 'toggle' | 'next' | 'previous') => send({ t: 'media', c })
/** The brightness of the monitors is on screen: their keys may have changed it. */
export const lookAtLights = () => send({ t: 'lights' })
/** Where the PC plays from. */
export const playFrom = (id: string) => send({ t: 'output', id })
/** A touch on the dark deck: the screens of the PC turn on too. */
export function wake() {
  pc.resting = false
  // Without the PC there is nothing to wake up, and nothing to say.
  if (socket?.readyState === WebSocket.OPEN) send({ t: 'wake' })
}
Object.assign(window, { nexusWake: wake })
/** 0 minutes: always. Nothing: it can sleep again. */
export const keepAwake = (minutes: number | null) => send({ t: 'awake', minutes })
export const turnScreen = (screen: string, on: boolean) => send({ t: 'turn', screen, on })
export const coverScreen = (screen: string, on: boolean) => send({ t: 'black', screen, on })
/** The list of the screens is open: a monitor may have been turned on with its own key. */
export const lookAtScreens = () => send({ t: 'turned' })
export const mute = (id: string) => send({ t: 'mute', id })
export const assign = (fader: number, target: string) => send({ t: 'assign', fader, target })
export const flipFaders = (on: boolean) => send({ t: 'flip', on })
export const setCount = (n: number) => send({ t: 'count', n })
export const calibrate = (step: 'start' | 'finish' | 'cancel') => send({ t: 'calibrate', step })

export function openPanel(entity: string | null) {
  pc.panelFor = entity
  pc.panel = null
  send({ t: 'panel', entity })
}
const pending: Record<string, { timer: number; next: (() => void) | null }> = {}
/** A gesture in the controls. While dragging only a few values a second pass; `end`: the last one, always passes. */
export function control(key: string, value: unknown, end: boolean) {
  const entity = pc.panelFor
  if (!entity) return
  const go = () => send({ t: 'control', entity, key, value })
  const slot = (pending[key] ??= { timer: 0, next: null })
  if (end) {
    clearTimeout(slot.timer)
    slot.timer = 0
    slot.next = null
    return go()
  }
  if (slot.timer) return void (slot.next = go)
  go()
  const tick = () => {
    const next = slot.next
    slot.next = null
    slot.timer = next ? window.setTimeout(tick, 200) : 0
    next?.()
  }
  slot.timer = window.setTimeout(tick, 200)
}

let wanted: Source | null = null
export function list(source: Source) {
  wanted = source
  pc.list = null
  send({ t: 'list', ...source })
}
let group: { set?: string; screen?: number } = {}
/** Without a group: the one in use. */
export function lookAtGroup(set?: string, screen?: number) {
  group = { set, screen }
  send({ t: 'groups', set, screen })
}
export const showPhoto = (set: string, screen: number, id: string) => send({ t: 'photo', set, screen, id })
export const pick = (n: number, queue: boolean) => send({ t: 'pick', n, queue })

// With several fingers several sliders move together.
const dragging = new Set<string>()
const frames = new Set<string>()
/** The number changes at once on screen; at most one value per frame goes to the PC. */
export function dragVolume(id: string, value: number) {
  if (pc.sure) forget(pc.sure.id !== id)
  dragging.add(id)
  const volume = pc.volumes[id]
  if (!volume) return
  volume.level = Math.round(Math.min(100, Math.max(0, value)))
  if (volume.ask) return
  if (frames.has(id)) return
  frames.add(id)
  requestAnimationFrame(() => {
    frames.delete(id)
    send({ t: 'vol', id, v: volume.level })
  })
}
/** `drop`: the gesture was interrupted. A gate doesn't move until it's tapped again. */
export function endDrag(id: string, drop = false) {
  const volume = pc.volumes[id]
  if (!dragging.delete(id) || !volume?.ask) return
  pc.sure = { id, v: volume.level ?? 0 }
  if (drop) return forget()
  // The PC takes note of the request: it moves only if the same one arrives a second time.
  send({ t: 'vol', ...pc.sure })
  sureFrom = Date.now()
  sureTimer = window.setTimeout(forget, 3000)
}
/** The real value of the sliders that ask for confirmation. */
const real: Record<string, number | null> = {}
let sureTimer = 0
let sureFrom = 0
function forget(back = true) {
  clearTimeout(sureTimer)
  if (back && pc.sure && pc.volumes[pc.sure.id]) pc.volumes[pc.sure.id].level = real[pc.sure.id] ?? null
  pc.sure = null
}
/** The second tap. */
export function confirmVolume() {
  // The PC doesn't take two taps in a hurry for a yes.
  if (!pc.sure || Date.now() - sureFrom < 450) return
  send({ t: 'vol', ...pc.sure })
  forget(false)
}
export const answerPhone = (id: number, ok: boolean) => send({ t: 'pair', id, ok })

/** The mouse wheel on a volume. */
export function wheel(e: WheelEvent, id: string) {
  const level = pc.volumes[id]?.level
  if (level === null || level === undefined) return
  dragVolume(id, level - Math.sign(e.deltaY) * 2)
  endDrag(id)
}
