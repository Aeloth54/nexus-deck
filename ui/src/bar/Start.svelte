<script module lang="ts">
  import type { Program } from './host.svelte'
  import type { Lately } from './host.svelte'
  /** From the last time, while they are read again. */
  let before: Program[] | null = null
  let recently: Lately | null = null
</script>

<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { tr, locale } from '../tr'
  import { asking, doing, viewing, piece, seeing, type Look, type Task as Job } from './about'
  import { calc } from './calc'
  import type { Item } from './Context.svelte'
  import { act, bar, canPower, find, icons, inside, known, lately as readLately, programs, readUser, remover, saveTiles, settings, togglePin, user, wantIcon, windows, type Found, type Known, type Power, type Task } from './host.svelte'
  import { powers as everyPower, safe } from './menus'
  import Tiles from './Tiles.svelte'
  import { added, has as pinnedHere, without } from './tiles'
  import { ask, asked, lately, nameOf as mindName, readMinds, seers, start, type Minds, type Talk as Said } from './minds.svelte'
  import { command, commands, use, used } from './recent'
  import { isQuestion } from './rich'
  import { pages, studio } from './settings'
  import Talk from './Talk.svelte'
  import { pc } from '../link.svelte'
  import { api, attempt } from '../studio/store.svelte'

  /** `center`: only the search, until something is written. `bare`: with nothing under it, also where the menu is whole. `run`: opened to write a command. `about`: the selected text, to do something with it; empty it's the usual search. `cut`: a piece of the screen instead. */
  let { onclose, onmenu, center = false, bare = false, run = false, about, cut }: { onclose: () => void; onmenu(e: MouseEvent, items: Item[], path?: string): void; center?: boolean; bare?: boolean; run?: boolean; about?: string; cut?: string } = $props()
  let all = $state.raw<Program[] | null>(before)
  const reading = programs().then((list) => (all = before = list))
  let open = $state.raw<Task[]>([])
  windows().then((list) => (open = list))
  let texts = $state.raw<{ key: string; text: string }[]>([])
  api<typeof texts>('texts').then((list) => (texts = list), () => {})
  const times = used()
  const last = commands()
  let text = $state('')
  let chosen = $state(0)

  let recent = $state.raw<Lately | null>(recently)
  readLately().then((now) => now && (recent = recently = now), () => {})
  readUser()
  /** What to look for. */
  type Only = 'all' | 'apps' | 'documents' | 'settings' | 'folders' | 'photos'
  const kinds: [Only, string][] = [['all', tr('All')], ['apps', tr('Apps')], ['documents', tr('Documents')], ['settings', tr('Settings')], ['folders', tr('Folders')], ['photos', tr('Photos')]]
  let only = $state<Only>('all')
  let set = $state.raw<{ name: string; path: string }[]>([])
  /** The group of apps that is open, and the letters to jump to. */
  let group = $state<number | null>(null)
  let letters = $state(false)
  let list = $state<HTMLElement>()

  let minds = $state.raw<Minds | null>(null)
  if (!untrack(() => run)) readMinds((now) => (minds = now))
  /** Which of the AIs is on the row: Tab goes to the next one. */
  let mind = $state(0)
  let talk = $state<Said | null>(null)
  let stop = new AbortController()
  $effect(() => () => stop.abort())
  function question(to: Said, words: string, show?: string) {
    text = ''
    talk = to
    stop.abort()
    stop = new AbortController()
    void ask(to, words, stop.signal, show)
  }
  /** What can be done with the selected text. */
  const jobs: [Job, string, string][] = [['sum', 'fa-align-left', tr('Summarize')], ['translate', 'fa-language', tr('Translate')], ['correct', 'fa-spell-check', tr('Correct#text')]]
  const looks: [Look, string, string][] = [['explain', 'fa-circle-question', tr('What does it mean?')], ['read', 'fa-align-left', tr('Read the text')], ['into', 'fa-language', tr('Translate the text')]]
  const able = $derived(cut ? seers(minds) : asked(minds))
  /** Who works on it. */
  const by = $derived.by(() => {
    const one = able[mind % able.length]
    return one && { id: one.id, name: mindName(one, minds!) }
  })
  function work(words: string, show: string, over = false) {
    const to = Object.assign(start(by!.id, by!.name), { about: true, over, picture: cut })
    question(to, words, cut ? show : `${show}\n${piece(about!, 110)}`)
  }
  function back() {
    stop.abort()
    talk = null
    chosen = 0
  }

  /** Start of the name, initials, start of a word, anywhere. */
  function score(name: string, q: string) {
    const n = name.toLowerCase()
    const words = n.split(/[\s\-._]+/).filter(Boolean)
    if (n.startsWith(q)) return 4
    if (words.map((w) => w[0]).join('').startsWith(q)) return 3
    if (words.some((w) => w.startsWith(q))) return 2
    return n.includes(q) ? 1 : 0
  }
  type Kind = 'app' | 'window' | 'page' | 'file' | 'folder' | 'web' | 'power' | 'run' | 'sum' | 'ask'
  /** `path` tells the rows of a group apart, and is what opens. */
  interface Row { path: string; name: string; kind: Kind; power?: Power; note?: string; app?: Program; window?: Task; icon?: string; copy?: string; glyph?: string; ask?(): void }
  const COLUMNS = 6
  const rank = <T,>(list: T[], name: (item: T) => string, q: string, much: (item: T) => number = () => 0) =>
    list.map((item) => [score(name(item), q), much(item), item] as const).filter(([s]) => s).sort(([a, x], [b, y]) => b - a || y - x).map(([, , item]) => item)
  const appRow = (app: Program): Row => ({ path: app.path, name: app.name, kind: 'app', app })
  const folderOf = (path: string) => path.slice(0, path.lastIndexOf('\\')) || path
  const nameOf = (path: string) => path.slice(path.lastIndexOf('\\') + 1) || path
  const query = $derived(text.trim())
  /** The whole menu, and not only the search. */
  const full = $derived(!query && !run && about === undefined && !cut && !talk && !(center && (bare || bar.bare)))

  let files = $state.raw<Found[]>([])
  let ready = $state(true)
  let documents = $state.raw<string[]>([])
  let runs = $state.raw<{ text: string; what: Known } | null>(null)
  /** What Enter waits for, or it would choose before the results arrive. */
  let looking: Promise<unknown> = Promise.resolve()
  const pause = (ms: number) => new Promise((done) => setTimeout(done, ms))
  $effect(() => {
    const q = talk || about || cut ? '' : query
    const kind = only
    if (q) settings().then((all) => (set = all), () => {})
    let old = false
    if (!q) return void ((files = []), (documents = []), (runs = null), (looking = Promise.resolve()))
    const command = known(q).catch(() => null).then((what) => {
      if (!old) runs = what && { text: q, what }
    })
    // Not at every letter, for those who write fast.
    const names = q.length < 2 || kind === 'apps' || kind === 'settings' ? Promise.resolve() : pause(40).then(async () => {
      if (old) return
      const found = await find(q, [...times].filter(([path]) => /^[A-Z]:/i.test(path)), kind).catch(() => null)
      if (!old && found) ((files = found.list), (ready = found.ready))
    })
    if (q.length < 2 || kind === 'apps' || kind === 'settings') files = []
    looking = Promise.all([command, names])
    const timer = setTimeout(async () => {
      const found = q.length < 3 || (kind !== 'all' && kind !== 'documents') ? [] : await inside(q).catch(() => [])
      if (!old) documents = found
    }, 350)
    return () => ((old = true), clearTimeout(timer))
  })

  const powers = $derived(everyPower.filter(([what]) => canPower(what)))
  const tools: [boolean, string, string][] = [[false, 'fa-font', tr('Copy text from the screen')], [true, 'fa-eye-dropper', tr('Pick a color from the screen')]]
  /** The first tap only asks. */
  let sure = $state<Power | null>(null)
  const site = /^https?:\/\/[^\s/]\S*$|^(?:localhost|\d{1,3}(?:\.\d{1,3}){3}|(?:[\w-]+\.)+(?:com|org|net|it|eu|io|dev|app|ai|me|tv|gg|co|uk|de|fr|es|ch|info|edu|gov|local))(?::\d+)?(?:\/\S*)?$/i
  /** The pages first, then what is inside them. */
  function setting(q: string, most: number): Row[] {
    const first = rank(pages, ([, name]) => name, q).map(([id, name]): Row => ({ path: `ms-settings:${id}`, name, kind: 'page' }))
    const names = new Set(first.map((r) => r.name.toLowerCase()))
    const paths = new Set(first.map((r) => r.path))
    // Every word counts, wherever it is.
    const words = q.split(/\s+/)
    const more = rank(set.filter((s) => words.every((w) => s.name.toLowerCase().includes(w))), (s) => s.name, words[0])
      .filter((s) => !names.has(s.name.toLowerCase()) && !paths.has(s.path) && !!paths.add(s.path + s.name))
    return [...first, ...more.map((s): Row => ({ path: `${s.path}#${s.name}`, name: s.name, kind: 'page', note: s.path.startsWith('ms-') ? undefined : tr('Control Panel') }))].slice(0, most)
  }
  const fileRow = (f: Found): Row => ({ path: f.path, name: f.name, kind: f.folder ? 'folder' : 'file', note: folderOf(f.path) })
  /** One kind of things, and more of them. */
  function some(q: string): [string, Row[]][] {
    const title = kinds.find(([k]) => k === only)![1]
    const seen = new Set(files.map((f) => f.path.toLowerCase()))
    const rows: Row[] = only === 'apps' ? rank(all ?? [], (p) => p.name, q, (p) => times.get(p.path) ?? 0).slice(0, 60).map(appRow) : only === 'settings' ? setting(q, 60) : files.map(fileRow)
    const deep = only === 'documents' ? documents.filter((p) => !seen.has(p.toLowerCase())).map((p): Row => ({ path: p, name: nameOf(p), kind: 'file', note: folderOf(p) })) : []
    return ([[title, rows], [tr('Inside the documents'), deep]] as [string, Row[]][]).filter(([, r]) => r.length)
  }
  /** Without accents; everything that isn't a letter goes together. */
  const letterOf = (name: string) => {
    const first = name.normalize('NFD').charAt(0).toUpperCase()
    return /[A-Z]/.test(first) ? first : '#'
  }
  const byLetter = $derived.by(() => {
    const found = new Map<string, Program[]>()
    for (const p of all ?? []) found.set(letterOf(p.name), [...(found.get(letterOf(p.name)) ?? []), p])
    return [...found].sort(([a], [b]) => (a === '#' ? -1 : b === '#' ? 1 : a.localeCompare(b)))
  })
  /** Those pinned here; without any, the ones opened the most. */
  const tiled = $derived.by((): Row[] => {
    const tiles = group === null ? bar.tiles : (bar.tiles[group]?.items ?? []).map((i) => ({ ...i, items: [] }))
    return tiles.map((t, i): Row => (t.items.length ? { path: `group:${i}`, name: t.name, kind: 'app', ask: () => (group = i) } : appRow(t)))
  })
  const whole = $derived.by((): [string, Row[]][] => {
    const often = bar.tiles.length ? [] : [...times].sort(([, a], [, b]) => b - a).flatMap(([path]) => (all ?? []).find((p) => p.path === path) ?? []).slice(0, COLUMNS)
    const fresh = (recent?.apps ?? []).flatMap((name) => (all ?? []).find((p) => p.name === name) ?? []).map((p): Row => ({ ...appRow(p), note: tr('New app') }))
    return ([
      [PINNED, tiled],
      [tr('Most used'), often.map(appRow)],
      [tr('Lately'), [...fresh, ...(recent?.files ?? []).map((f): Row => ({ path: f.path, name: f.name, kind: 'file', note: folderOf(f.path) }))].slice(0, 6)],
      ...byLetter.map(([letter, apps]): [string, Row[]] => [letter, apps.map(appRow)]),
    ] as [string, Row[]][]).filter(([, rows]) => rows.length)
  })
  const PINNED = tr('Pinned')
  const groups = $derived.by((): [string, Row[]][] => {
    if (about || cut) {
      if (!by) return []
      const rows = query
        ? [{ path: 'ask', name: tr('Ask {0}', by.name), kind: 'ask' as const, ask: () => work(cut ? seeing(query) : asking(query, about!), query) }]
        : cut ? looks.map(([look, glyph, title]): Row => ({ path: glyph, name: title, kind: 'power', ask: () => work(viewing(look, locale), title) }))
        : jobs.map(([job, glyph, title]): Row => ({ path: glyph, name: title, kind: 'power', ask: () => work(doing(job, about!, locale), title, job !== 'sum') }))
      return [[able.length > 1 ? tr('With {0}. Tab for another AI', by.name) : tr('With {0}', by.name), rows]]
    }
    if (!query && run) return !last.length ? [[tr('For example'), ['notepad', '%appdata%', 'ipconfig /all'].map((c): Row => ({ path: c, name: c, kind: 'run' }))]] : [[tr('Last commands'), last.map((c): Row => ({ path: c, name: c, kind: 'run' }))]].filter(([, rows]) => rows.length) as [string, Row[]][]
    const late = lately()
    const again: [string, Row[]][] = late ? [[tr('AI'), [{ path: 'again', name: tr('Go back to the talk with {0}', late.name), note: late.turns[0]?.show ?? late.turns[0]?.text, kind: 'ask', ask: () => (talk = late) }]]] : []
    if (!query) return full ? [...again, ...whole] : center ? again : [['', (all ?? []).map(appRow)]]
    const q = query.toLowerCase()
    if (only !== 'all') return some(q)
    const sum = calc(query, locale === 'it-IT')
    const apps = rank(all ?? [], (p) => p.name, q, (p) => times.get(p.path) ?? 0).slice(0, 8)
    const web: Row = { path: `https://www.google.com/search?q=${encodeURIComponent(query)}`, name: tr('Search “{0}” on the web', query), kind: 'web' }
    const clear = isQuestion(query)
    const who = asked(minds)
    const to = who[mind % who.length]
    const asks: [string, Row[]] = [tr('AI'), to ? [{ path: 'ask', name: tr('Ask {0}', mindName(to, minds!)), note: who.length > 1 ? tr('Tab for another AI') : clear ? undefined : 'Tab', kind: 'ask', ask: () => question(start(to.id, mindName(to, minds!)), query) }] : []]
    const what = runs?.text === query ? runs.what : null
    const row: Row[] = site.test(query)
      ? [{ path: /^https?:/i.test(query) ? query : `${/^(localhost|[\d.]+(:|\/|$))/i.test(query) ? 'http' : 'https'}://${query}`, name: tr('Open {0}', query), kind: 'web' }]
      : what ? [{ path: query, name: query, kind: 'run', note: what.path === query ? undefined : what.path, icon: what.path.startsWith('\\\\') ? undefined : what.path }] : []
    // A plain word is often the name of a command that nobody was looking for.
    const plain = run || !what || what.kind !== 'console' || /[\s.\\]/.test(query)
    const first = plain && (run || what?.kind !== 'program' || !apps.some((p) => score(p.name, q) === 4))
    const command: [string, Row[]] = [tr('Run#command'), row]
    const seen = new Set(files.map((f) => f.path.toLowerCase()))
    return ([
      [tr('Result'), sum ? [{ path: '=', name: sum.show, kind: 'sum', copy: sum.copy, note: tr('Enter copies it') }] : []],
      ...(clear ? [asks] : []),
      ...(first ? [command] : []),
      [tr('Apps'), apps.map(appRow)],
      ...(first || !plain ? [] : [command]),
      [tr('Open windows'), rank(open, (t) => `${t.title} ${t.name}`, q).slice(0, 5).map((t) => ({ path: `${t.id}`, name: t.title, kind: 'window', window: t, note: t.name, icon: t.path }))],
      [tr('Tools'), rank(tools, ([, , name]) => name, q).map(([color, glyph, name]) => ({ path: glyph, name, kind: 'power', ask: () => (onclose(), act({ t: 'take', color })) }))],
      [tr('Scenes'), rank(pc.scenes.list, (s) => s.name, q).map((s) => ({ path: s.id, name: s.name, kind: 'power', glyph: 'fa-clapperboard', ask: () => (onclose(), attempt(api('scenes/start', 'POST', { id: s.id }))) }))],
      ['Nexus', rank(studio, ([, name]) => name, q).slice(0, 3).map(([page, name]) => ({ path: `nexus:${page}`, name: tr('Nexus: {0}', name.split('/')[0]), kind: 'page', glyph: 'fa-sliders', ask: () => (onclose(), act({ t: 'studio', page })) }))],
      [tr('Ready texts'), rank(texts, (t) => `${t.key} ${t.text}`, q).slice(0, 4).map((t) => ({ path: t.key, name: t.text.replace(/\s+/g, ' ').slice(0, 120), kind: 'power', icon: undefined, glyph: 'fa-quote-left', note: t.key, ask: () => (onclose(), act({ t: 'insert', text: t.text })) }))],
      [tr('Settings'), setting(q, 5)],
      [tr('PC'), rank(powers, ([, , name]) => name, q).map(([power, glyph, name]) => ({ path: glyph, name: sure === power ? tr('{0}?', name) : name, kind: 'power', power }))],
      [tr('Files and folders'), files.map((f) => ({ path: f.path, name: f.name, kind: f.folder ? 'folder' : 'file', note: folderOf(f.path) }))],
      [tr('Inside the documents'), documents.filter((p) => !seen.has(p.toLowerCase())).map((p) => ({ path: p, name: nameOf(p), kind: 'file', note: folderOf(p) }))],
      [tr('Web'), [web]],
      ...(clear ? [] : [asks]),
      ...(plain ? [] : [command]),
    ] as [string, Row[]][]).filter(([, rows]) => rows.length)
  })
  const found = $derived(groups.flatMap(([, rows]) => rows))
  const glyphs: Record<Kind, string> = { app: 'fa-window-maximize', window: 'fa-window-maximize', page: 'fa-gear', file: 'fa-file', folder: 'fa-folder', web: 'fa-globe', power: '', run: 'fa-terminal', sum: 'fa-calculator', ask: 'fa-robot' }
  const pinned = (p: Program) => bar.pins.find((b) => b.path === p.path || (p.exe && b.exe === p.exe))
  /** `admin`: as administrator, where it makes sense. */
  function go(p: Row | undefined, admin = false) {
    if (!p) return
    if (p.power) return power(p.power)
    if (p.ask) return p.ask()
    if (p.copy) {
      navigator.clipboard.writeText(p.copy).catch(() => {})
      onclose()
      // Ready to paste.
      return act({ t: 'back' })
    }
    if (p.kind === 'page') act({ t: 'launch', path: p.path.replace(/#[^#]*$/, '') })
    else if (p.window) act({ t: 'show', id: p.window.id })
    else if (p.kind === 'run') {
      command(p.path)
      act({ t: 'run', text: p.path, admin })
    } else {
      if (p.kind !== 'web') use(p.path)
      act(admin && p.app ? { t: 'run', text: p.path, admin } : { t: 'launch', path: p.path })
    }
    onclose()
  }
  function pin(p: Program) {
    const old = pinned(p)
    togglePin({ path: p.path, name: p.name, exe: p.exe, pin: old ?? null, tasks: [] })
  }
  let entering = false
  async function enter(e: KeyboardEvent) {
    // Pressed twice it opens once.
    if (entering) return
    const q = query
    if (q && !chosen) {
      entering = true
      await Promise.race([Promise.all([looking, all ?? reading]), pause(400)])
      await tick()
      entering = false
      if (query !== q) return
    }
    const p = found[chosen]
    if (e.ctrlKey && !e.shiftKey && (p?.kind === 'file' || p?.kind === 'folder')) reveal(p.path)
    else go(p, e.ctrlKey && e.shiftKey)
  }
  /** Whether the grid is there, and where its first one is among all. */
  const tiles = $derived(full && !!tiled.length)
  const first = $derived(groups.slice(0, Math.max(0, groups.findIndex(([title]) => title === PINNED))).reduce((n, [, rows]) => n + rows.length, 0))
  function jump(letter: string) {
    letters = false
    tick().then(() => list?.querySelector(`[data-letter="${CSS.escape(letter)}"]`)?.scrollIntoView({ block: 'start' }))
  }
  function keys(e: KeyboardEvent) {
    if (talk) {
      if (e.key !== 'Enter' || e.isComposing) return
      e.preventDefault()
      // Alone it asks again what had no answer.
      const words = query || (talk.why && talk.turns.at(-1)?.mine ? talk.turns.at(-1)!.text : '')
      if (words && !talk.busy) question(talk, words, query ? undefined : talk.turns.at(-1)!.show)
      return
    }
    if ((about || cut) && e.key === 'Tab') return (e.preventDefault(), void mind++)
    const row = found.findIndex((p) => p.path === 'ask' && p.kind === 'ask')
    if (e.key === 'Enter') enter(e)
    else if (e.key === 'Tab' && !e.shiftKey && row >= 0) {
      // The first time it goes to the row.
      if (chosen === row) mind++
      else chosen = row
    }
    else if (tiles && chosen >= first && chosen < first + tiled.length && /^Arrow/.test(e.key)) {
      // In the grid, one row at a time.
      const at = chosen - first
      const next = at + { ArrowDown: COLUMNS, ArrowUp: -COLUMNS, ArrowRight: 1, ArrowLeft: -1 }[e.key]!
      chosen = next < 0 ? (e.key === 'ArrowUp' ? Math.max(first - 1, 0) : chosen) : Math.min(first + Math.min(next, tiled.length), found.length - 1)
    }
    else if (e.ctrlKey && query && e.key >= '1' && e.key <= '6') only = kinds[Number(e.key) - 1][0]
    else if (e.key === 'ArrowDown') chosen = Math.min(chosen + 1, found.length - 1)
    else if (e.key === 'ArrowUp') chosen = Math.max(chosen - 1, 0)
    else return
    e.preventDefault()
  }
  function reveal(path: string) {
    act({ t: 'reveal', path })
    onclose()
  }
  function menu(e: MouseEvent, p: Row) {
    e.preventDefault()
    e.stopPropagation()
    const items: Item[] = [{ icon: 'fa-arrow-up-right-from-square', name: tr('Open'), run: () => go(p) }]
    // The apps of the store can't be opened as administrator.
    if (p.app?.exe || (p.kind === 'file' && /\.(exe|bat|cmd|msc)$/i.test(p.path))) items.push({ icon: 'fa-shield-halved', name: tr('Run as administrator'), run: () => (use(p.path), act({ t: 'run', text: p.path, admin: true }), onclose()) })
    if (p.app) {
      const app = p.app
      const here = pinnedHere(bar.tiles, app)
      items.push({ icon: here ? 'fa-link-slash' : 'fa-table-cells', name: here ? tr('Remove from Start') : tr('Pin to Start'), run: () => saveTiles(here ? without(bar.tiles, app) : added(bar.tiles, app)) })
      items.push({ icon: pinned(app) ? 'fa-link-slash' : 'fa-thumbtack', name: pinned(app) ? tr('Remove from the bar') : tr('Keep on the bar'), run: () => pin(app) })
      items.push({ icon: 'fa-trash', name: tr('Uninstall…'), bad: true, stays: true, run: async () => {
        const name = await remover(app.path).catch(() => null)
        const remove = () => (act({ t: 'uninstall', path: app.path }), onclose())
        // Without a name it's Windows that asks.
        if (!name) return remove()
        onmenu(e, [{ icon: 'fa-trash', name: tr('Uninstall “{0}”?', name), bad: true, run: remove }, { icon: 'fa-xmark', name: tr('Cancel'), run() {} }])
      } })
    }
    if (p.kind === 'file' || p.kind === 'folder') items.push({ icon: 'fa-folder-open', name: tr('Open its folder'), run: () => reveal(p.path) })
    const real = p.kind === 'app' || p.kind === 'file' || p.kind === 'folder'
    if (items.length > 1) onmenu(e, items, real ? p.path : undefined)
  }
  /** The icons are asked for only when the row is about to be seen: there can be hundreds. */
  const lazy = (path: string) => (row: HTMLElement) => {
    const watch = new IntersectionObserver(([e]) => e.isIntersecting && (wantIcon(path), watch.disconnect()), { rootMargin: '120px' })
    watch.observe(row)
    return () => watch.disconnect()
  }
  /** What has an icon of its own. */
  const picture = (p: Row) => p.icon ?? (['app', 'file', 'folder'].includes(p.kind) ? p.path : undefined)
  const follow = (on: boolean) => (row: HTMLElement) => void (on && (chosen > 0 || query) && row.scrollIntoView({ block: 'nearest' }))

  $effect(() => {
    if (!sure) return
    const timer = setTimeout(() => (sure = null), 4000)
    return () => clearTimeout(timer)
  })
  function power(what: Power) {
    if (!safe.includes(what) && sure !== what) return void (sure = what)
    act({ t: 'power', what })
    onclose()
  }
</script>

{const hint = $derived(talk ? tr('Ask something else') : about ? tr('Or ask something about this text') : cut ? tr('Or ask something about this picture') : run ? tr('Write a command, a folder or an address') : tr('Search or calculate anything'))}
<!-- svelte-ignore a11y_autofocus -->
<input class={['filter', { center }]} bind:value={text} oninput={() => (chosen = 0)} onkeydown={keys} autofocus spellcheck="false" placeholder={hint} aria-label={hint} {@attach (e) => (e as HTMLInputElement).focus()} />
<!-- The keyboard always stays in the search box. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
{#if talk}<Talk {talk} {onclose} onback={back} onstop={() => stop.abort()} />{:else}
{#if cut}
  {#if minds && !able.length}<p class="about">{asked(minds).length ? tr('This AI can’t look at pictures from here.') : tr('No AI is chosen: Studio, Connections, AI.')}</p>{/if}
  <img class="cut" src={cut} alt={tr('The piece of the screen')} />
{:else if query && about === undefined && !run}
  <div class="kinds" role="group" aria-label={tr('What to look for')}>{#each kinds as [kind, name], i (kind)}<button class={{ on: only === kind }} aria-pressed={only === kind} title="Ctrl+{i + 1}" onmousedown={(e) => e.preventDefault()} onclick={() => ((only = kind), (chosen = 0))}>{name}</button>{/each}</div>
{:else if about || (about === '' && !query)}
  <p class="about">{#if !about}{tr('No text is selected. Select some in any app, then press Win+Q.')}{:else if minds && !asked(minds).length}{tr('No AI is chosen: Studio, Connections, AI.')}{:else}{piece(about, 220)}{/if}</p>
{/if}
<div class={['list', { center, empty: center && !found.length }]} bind:this={list} onmousedown={(e) => (e.target as HTMLElement).tagName !== 'INPUT' && e.preventDefault()}>
  {#if letters && full}
    <div class="letters">{#each byLetter as [letter] (letter)}<button onclick={() => jump(letter)}>{letter}</button>{/each}</div>
  {:else}
  {#if full && !bar.tiles.length}<p>{tr('Right click an app to pin it here.')}</p>{/if}
  {#each groups as [title, rows] (title)}
    {const alphabet = $derived(full && title.length === 1)}
    {#if alphabet}<h3 data-letter={title}><button onclick={() => (letters = true)} title={tr('Go to a letter')}>{title}</button></h3>
    {:else if title && !(title === PINNED && group !== null)}<h3>{title}</h3>{/if}
    {#if full && title === PINNED}<Tiles on={chosen - first} bind:inside={group} go={(p) => go(appRow(p))} menu={(e, p) => menu(e, appRow(p))} />
    {:else}<div class={{ two: full && title === tr('Lately') }}>
    {#each rows as p (p.path)}
      {const on = $derived(p === found[chosen])}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class={['row', { on }]} oncontextmenu={(e) => menu(e, p)} {@attach picture(p) ? lazy(picture(p)!) : undefined} {@attach follow(on)}>
        <button class="app" onclick={() => go(p)} title={p.note && !p.window && !p.copy && !p.ask ? p.path : undefined}>
          {#if icons[picture(p) ?? '']}<img src={icons[picture(p)!]} alt="" draggable="false" />{:else}<i class="fa-solid {p.glyph ?? (glyphs[p.kind] || p.path)}"></i>{/if}<span class={{ sum: p.copy }}>{p.name}{#if p.note}<small>{p.note}</small>{/if}</span>
        </button>
        {#if p.app}
          {const app = $derived(p.app)}
          <button class={['pin', { on: pinned(app) }]} onclick={() => pin(app)} aria-pressed={!!pinned(app)} aria-label={tr('Keep {0} on the bar', p.name)} title={pinned(app) ? tr('Remove from the bar') : tr('Keep on the bar')}><i class="fa-solid fa-thumbtack"></i></button>
        {:else if p.kind === 'file' || p.kind === 'folder'}
          <button class="pin" onclick={() => reveal(p.path)} aria-label={tr('Open the folder of {0}', p.name)} title={tr('Open its folder')}><i class="fa-solid fa-folder-open"></i></button>
        {/if}
      </div>
    {/each}</div>{/if}
  {/each}
  {/if}
  {#if query && only !== 'all' && !found.length}<p>{tr('Nothing with this name')}</p>{/if}
  {#if !all}<p>{tr('Reading the apps…')}</p>{:else if query && !ready}<p>{tr('The disks are being read for the first time: some files may be missing.')}</p>{/if}
</div>{/if}
{#if (full || !center) && !talk}<footer>
  {#if user.now}
    {const me = $derived(user.now)}
    <button class="me" title={tr('Your account')} onclick={(e) => onmenu(e, [{ icon: 'fa-user', name: tr('Your account'), run: () => (act({ t: 'launch', path: 'ms-settings:yourinfo' }), onclose()) }, ...(['lock', 'switch', 'signout'] as const).map((what): Item => { const [, icon, name] = everyPower.find(([w]) => w === what)!; return { icon, name, sure: safe.includes(what) ? undefined : tr('{0}?', name), run: () => (act({ t: 'power', what }), onclose()) } })])}>
      {#if me.image}<img src={me.image} alt="" />{:else}<i class="fa-solid fa-circle-user"></i>{/if}<span>{me.name}</span>
    </button>
  {/if}
  {#each powers.filter(([what]) => !['lock', 'switch', 'signout'].includes(what) || !user.now) as [what, icon, name] (what)}
    <button class={{ sure: sure === what }} onclick={() => power(what)} onmouseleave={() => (sure = null)} title={name} aria-label={name}>
      <i class="fa-solid {icon}"></i>{#if sure === what}{tr('{0}?', name)}{/if}
    </button>
  {/each}
  <button class="set" onclick={() => (act({ t: 'launch', path: 'ms-settings:' }), onclose())} title={tr('Windows settings')} aria-label={tr('Windows settings')}><i class="fa-solid fa-gear"></i></button>
</footer>{/if}

<style>
  .filter { flex: none; height: 38px; margin: 10px; padding: 0 12px; border-radius: 8px; background: var(--s2); border: 1px solid var(--s3); color: var(--tx); font: inherit; outline: none; }
  .filter:focus { border-color: var(--blue); }
  .list { flex: 1; overflow-y: auto; scrollbar-width: none; padding: 0 8px 10px; mask-image: linear-gradient(#000 calc(100% - 22px), transparent); }
  .filter.center { height: 56px; margin: 0; padding: 0 20px; border: none; border-radius: 12px; background: none; font-size: 20px; }
  .list.center { border-top: 1px solid var(--s3); padding-top: 8px; }
  .about { flex: none; margin: 0 20px 12px; padding: 2px 0 2px 12px; border-left: 2px solid var(--s3); line-height: 1.45; overflow-wrap: anywhere; }
  .cut { flex: none; align-self: flex-start; max-width: calc(100% - 40px); max-height: 150px; margin: 0 20px 14px; border-radius: 8px; outline: 1px solid var(--s3); }
  .list.empty { display: none; }
  h3 { padding: 8px 8px 4px; font-size: 11px; font-weight: 600; color: var(--dim); }
  .row { display: flex; min-height: 38px; border-radius: 7px; }
  .row:hover, .row.on { background: var(--s2); }
  .app { flex: 1; min-width: 0; display: flex; align-items: center; gap: 11px; padding: 0 8px; text-align: left; }
  .app img, .app i { width: 22px; height: 22px; flex: none; }
  .app i { display: grid; place-items: center; color: var(--dim); }
  .app span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .sum { padding: 5px 0; font-size: 20px; }
  small { display: block; font-size: 11px; color: var(--dim); overflow: hidden; text-overflow: ellipsis; }
  .pin { width: 34px; color: var(--dim); opacity: 0; }
  .row:hover .pin, .pin.on, .pin:focus-visible { opacity: 1; }
  .pin.on { color: var(--gold); }
  p { color: var(--dim); padding: 8px; }
  footer { flex: none; display: flex; gap: 4px; padding: 8px; border-top: 1px solid var(--s3); }
  footer button { min-width: 38px; height: 36px; padding: 0 10px; border-radius: 7px; color: var(--dim); display: flex; align-items: center; justify-content: center; gap: 8px; }
  footer button:hover { background: var(--s2); color: var(--tx); }
  footer .sure { background: var(--bad); color: var(--on-bad); font-weight: 600; }
  .set { margin-left: auto; }
  .me { min-width: 0; margin-right: auto; }
  .me img { width: 24px; height: 24px; border-radius: 50%; }
  .me i { font-size: 20px; }
  .me span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .me ~ .set { margin-left: 0; }
  .kinds { flex: none; display: flex; flex-wrap: wrap; gap: 4px; padding: 0 12px 8px; }
  .kinds button { height: 28px; padding: 0 11px; border-radius: 14px; color: var(--dim); font-size: 12px; }
  .kinds button:hover { background: var(--s2); }
  .kinds .on { background: var(--s3); color: var(--tx); font-weight: 600; }
  .two { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0 6px; }
  h3 button { min-width: 26px; height: 22px; margin-left: -6px; border-radius: 6px; font-weight: 700; color: var(--blue); }
  h3 button:hover { background: var(--s2); }
  .letters { display: grid; grid-template-columns: repeat(auto-fill, minmax(56px, 1fr)); gap: 6px; padding: 10px 4px; }
  .letters button { height: 48px; border-radius: 8px; background: var(--s2); font-size: 16px; font-weight: 600; }
  .letters button:hover { background: var(--s3); }
</style>
