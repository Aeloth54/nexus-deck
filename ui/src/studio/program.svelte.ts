// The settings of the program itself. They are saved together, and three pages show a part of them.
import { onDestroy } from 'svelte'
import { toast } from '../link.svelte'
import { locale, tr } from '../tr'
import { api, attempt } from './store.svelte'

export interface Update { version: string | null; checked: boolean; installing: boolean; error: string | null; when: number | null; news: { version: string; text: string }[] }
export interface Phone { id: string; name: string; since: number; here: string | null }
interface Sys {
  version: string; folder: string; lan: boolean; faders: boolean; autostart: boolean
  phone: string | null; phones: Phone[]; installed: boolean; auto: boolean; rests: boolean; share: boolean; tint: boolean; language: string | null; update: Update
}

class System {
  now = $state<Sys | null>(null)
  /** Something was asked about the updates: what arrives meanwhile is older. */
  busy = $state(false)
  why = $state('')
}
export const system = new System()

export const read = () => api<Sys>('system').then((n) => ((system.now = n), (system.why = '')), (e) => (system.why = e.message))
/** To call from the pages that show it. */
export function follow() {
  read()
  // Phones and updates change by themselves; the switches don't.
  const timer = setInterval(async () => {
    const now = await api<Sys>('system').catch(() => null)
    if (now && system.now && !system.busy) Object.assign(system.now, { phones: now.phones, phone: now.phone, update: now.update })
  }, 3000)
  onDestroy(() => clearInterval(timer))
}

export const restarting = () => toast(system.now?.installed ? tr('Nexus is restarting…') : tr('It takes effect at the next start'))
/** To call after every change to `system.now`. */
export async function change() {
  const { lan, faders, autostart, auto, rests, share, tint, language } = system.now!
  const answer = await attempt(api<{ restart: boolean }>('system', 'PUT', { lan, faders, autostart, auto, rests, share, tint, language }))
  if (answer?.restart) restarting()
  if (!answer) read()
}

/** The deck works from the home network: it's turned on by whoever connects a phone. */
export async function connectPhones() {
  if (!system.now) await read()
  if (!system.now || system.now.lan) return
  system.now.lan = true
  await change()
}

export function when(t: number) {
  const d = new Date(t * 1000)
  const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(d).setHours(0, 0, 0, 0)) / 86_400_000)
  const day = days === 0 ? tr('Today') : days === 1 ? tr('Yesterday') : d.toLocaleDateString(locale, { weekday: 'short', day: 'numeric', month: 'short' })
  return `${day}, ${d.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })}`
}
