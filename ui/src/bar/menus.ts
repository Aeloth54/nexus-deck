// The menus of the right click on what is on the bar: what Windows has in the same place.
import { tr } from '../tr'
import { divider, type Item } from './Context.svelte'
import { act, bar, chooseShell, deskName, known, rename, type MenuItem, type Power, type Task } from './host.svelte'

const open = (path: string) => () => act({ t: 'launch', path })
const run = (text: string, admin = false) => () => act({ t: 'run', text, admin })
const page = (icon: string, name: string, path: string): Item => ({ icon, name, run: open(`ms-settings:${path}`) })

export const powers: [Power, string, string][] = [
  ['lock', 'fa-lock', tr('Lock#PC')], ['switch', 'fa-users', tr('Switch user')], ['sleep', 'fa-moon', tr('Sleep')], ['hibernate', 'fa-snowflake', tr('Hibernate')],
  ['signout', 'fa-right-from-bracket', tr('Sign out')], ['update', 'fa-download', tr('Update and restart')], ['restart', 'fa-rotate-right', tr('Restart')], ['shutdown', 'fa-power-off', tr('Shut down')],
]
/** Nothing is lost with these. */
export const safe: Power[] = ['lock', 'switch', 'sleep', 'hibernate']
export const powerItems = (has: (what: Power) => boolean): Item[] => powers.filter(([what]) => has(what)).map(([what, icon, name]) => ({ icon, name, sure: safe.includes(what) ? undefined : tr('{0}?', name), run: () => act({ t: 'power', what }) }))

/** The program of the black windows: not every Windows has the new one. */
const terminal = (admin: boolean) => async () => {
  const here = await known('wt').catch(() => null)
  act({ t: 'run', text: here ? 'wt' : 'powershell', admin })
}

/** As with Win+X. */
export const ofStart = (search: () => void, command: () => void, has: (what: Power) => boolean): Item[] => [
  page('fa-box-open', tr('Installed apps'), 'appsfeatures'),
  page('fa-battery-half', tr('Power options'), 'powersleep'),
  { icon: 'fa-list-check', name: tr('Event Viewer'), run: run('eventvwr.msc') },
  page('fa-circle-info', tr('System#PC'), 'about'),
  { icon: 'fa-microchip', name: tr('Device Manager'), run: run('devmgmt.msc') },
  page('fa-network-wired', tr('Network connections'), 'network-status'),
  { icon: 'fa-hard-drive', name: tr('Disk Management'), run: run('diskmgmt.msc') },
  { icon: 'fa-screwdriver-wrench', name: tr('Computer Management'), run: run('compmgmt.msc') },
  divider,
  { icon: 'fa-terminal', name: tr('Terminal'), run: terminal(false) },
  { icon: 'fa-shield-halved', name: tr('Terminal (administrator)'), run: terminal(true) },
  divider,
  { icon: 'fa-chart-line', name: tr('Task Manager'), run: open('taskmgr.exe') },
  { icon: 'fa-gear', name: tr('Windows settings'), run: open('ms-settings:') },
  { icon: 'fa-folder', name: tr('File Explorer'), run: open('explorer.exe') },
  { icon: 'fa-magnifying-glass', name: tr('Search'), run: search },
  { icon: 'fa-chevron-right', name: tr('Run#command'), run: command },
  divider,
  { icon: 'fa-power-off', name: tr('Shut down or sign out'), items: powerItems(has) },
  { icon: 'fa-display', name: tr('Desktop'), run: () => act({ t: 'windows', what: 'desktop' }) },
  { icon: 'fa-sliders', name: tr('Change the bar'), run: () => act({ t: 'studio', page: 'bar' }) },
]

export const ofVolume = (): Item[] => [
  page('fa-sliders', tr('Volume mixer of Windows'), 'apps-volume'),
  page('fa-volume-high', tr('Sound settings'), 'sound'),
  { icon: 'fa-headphones', name: tr('Playback and recording devices'), run: run('mmsys.cpl') },
  page('fa-screwdriver-wrench', tr('Something doesn’t work?'), 'troubleshoot'),
  divider,
  { icon: 'fa-layer-group', name: tr('Volumes and groups of Nexus'), run: () => act({ t: 'studio', page: 'audio' }) },
]
export const ofNet = (): Item[] => [
  page('fa-network-wired', tr('Network and internet'), 'network-status'),
  page('fa-wifi', tr('Wi-Fi'), 'network-wifi'),
  { icon: 'fa-ethernet', name: tr('Network adapters'), run: run('ncpa.cpl') },
  page('fa-tower-broadcast', tr('Mobile hotspot'), 'network-mobilehotspot'),
  page('fa-screwdriver-wrench', tr('Something doesn’t work?'), 'troubleshoot'),
]
export const ofClock = (): Item[] => [
  page('fa-clock', tr('Date and time'), 'dateandtime'),
  page('fa-language', tr('Language and region'), 'regionlanguage'),
  page('fa-bell', tr('Notifications'), 'notifications'),
  { icon: 'fa-calendar-days', name: tr('Calendars of Nexus'), run: () => act({ t: 'studio', page: 'links' }) },
]
export const ofNotices = (quiet: boolean | null): Item[] => [
  ...(quiet === null ? [] : [{ icon: 'fa-bell-slash', name: quiet ? tr('Notifications can disturb again') : tr('Do not disturb'), run: () => act({ t: 'quiet', on: !quiet }) }]),
  { icon: 'fa-broom', name: tr('Clear all'), run: () => act({ t: 'dismiss', id: null }) },
  page('fa-gear', tr('Notification settings'), 'notifications'),
]

/** What was in the corner of every window. */
export const ofWindow = (task: Task): Item[] => {
  const one = (icon: string, name: string, what: 'restore' | 'move' | 'size' | 'minimize' | 'maximize', off = false): Item => ({ icon, name, off, run: () => act({ t: 'system', id: task.id, what }) })
  return [
    one('fa-window-restore', tr('Restore#window'), 'restore'), one('fa-up-down-left-right', tr('Move#window'), 'move', task.away), one('fa-up-right-and-down-left-from-center', tr('Size#window'), 'size', task.away),
    one('fa-window-minimize', tr('Minimize'), 'minimize', task.away), one('fa-window-maximize', tr('Maximize'), 'maximize'), divider,
    ...(bar.sends ? [{ icon: 'fa-clone', name: tr('Move to another desktop'), items: ofDesks([task]) }] : []),
    { icon: 'fa-xmark', name: tr('Close#window'), run: () => act({ t: 'close', id: task.id }) }, ending(task),
  ]
}
/** Windows of an app to another desktop, one or all. */
export const ofDesks = (tasks: Task[]): Item[] => {
  const to = (ids: number[]): Item[] => [
    ...bar.desks.names.flatMap((_, at) => (at === bar.desks.now ? [] : [{ icon: 'fa-clone', name: deskName(at), run: () => act({ t: 'send', ids, at }) }])),
    { icon: 'fa-plus', name: tr('New desktop'), run: () => act({ t: 'send', ids, at: null }) },
  ]
  if (tasks.length === 1) return to([tasks[0].id])
  return [
    ...to(tasks.map((t) => t.id)).map((item, i, all) => ({ ...item, name: i < all.length - 1 ? tr('All to {0}', item.name) : tr('All to a new desktop') })),
    divider,
    ...tasks.map((t): Item => ({ icon: 'fa-window-maximize', name: t.title, items: to([t.id]) })),
  ]
}
/** For the programs that don't answer any more. */
export const ending = (task: Task): Item => ({ icon: 'fa-skull', name: tr('End the program'), bad: true, off: task.exe === 'explorer.exe', sure: tr('End it? What isn’t saved is lost'), run: () => act({ t: 'kill', id: task.id }) })

/** Those that the bar has already, with its own words. */
const ours = ['open', 'runas', 'uninstall', 'taskbarpin', 'taskbarunpin', 'pintostartscreen', 'startpin', 'startunpin']
/** The menu of Windows as one of the bar. `path`: the file, that Nexus renames by itself. */
export function ofWindows(list: MenuItem[], path: string, done: () => void, above: number[] = []): Item[] {
  const items = list.flatMap((m, i): Item[] => {
    if (m.line) return [divider]
    if (!above.length && ours.includes(m.verb ?? '')) return []
    const at = [...above, i]
    const item: Item = { name: m.name, keys: m.keys, off: m.off, on: m.on }
    if (m.items.length) return [{ ...item, items: ofWindows(m.items, path, done, at) }]
    if (m.verb === 'rename') return /^[a-z]:\\[^\\]/i.test(path) ? [{ ...item, write: path.slice(path.lastIndexOf('\\') + 1), run: (name) => (void rename(path, name!), done()) }] : []
    return [{ ...item, bad: m.verb === 'delete', run: () => (void chooseShell(at), done()) }]
  })
  return tidy(items)
}
/** Never two lines in a row, nor at the ends. */
export const tidy = (items: Item[]) => items.filter((item, i) => !item.line || (i > 0 && !items[i - 1].line && items.slice(i).some((rest) => !rest.line)))
