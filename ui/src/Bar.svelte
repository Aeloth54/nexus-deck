<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { tr, locale } from './tr'
  import Agenda from './Agenda.svelte'
  import { clock } from './clock.svelte'
  import Forecast from './Forecast.svelte'
  import Icon from './Icon.svelte'
  import { connect, coverScreen, dragVolume, endDrag, keepAwake, lookAtLights, lookAtScreens, mute, pc, playFrom, turnScreen, wheel } from './link.svelte'
  import Meter from './Meter.svelte'
  import Player from './Player.svelte'
  import { act, apps, askMenu, bar, canPower, chooseMenu, closeShell, deskName, jump, jumps, readQuick, readUser, shellMenu, tongues, icons, kept, readAi, readLink, room, shape, toggleIcon, togglePin, wantIcon, type MenuItem, type Touch, type App, type Task, type TrayIcon, type Jump, type Tongue } from './bar/host.svelte'
  import Ai from './bar/Ai.svelte'
  import Clips from './bar/Clips.svelte'
  import Peek from './bar/Peek.svelte'
  import { Arranger } from './bar/arrange.svelte'
  import { home, modules, ZONES } from './bar/modules'
  import Levels from './bar/Levels.svelte'
  import Net from './bar/Net.svelte'
  import Phone from './bar/Phone.svelte'
  import Scenes from './bar/Scenes.svelte'
  import Context, { divider, type Item } from './bar/Context.svelte'
  import { ending, ofClock, ofNet, ofNotices, ofStart, ofVolume, ofWindow, ofWindows, tidy } from './bar/menus'
  import Quick from './bar/Quick.svelte'
  import Start from './bar/Start.svelte'
  import Switch from './bar/Switch.svelte'
  import TrayButton from './bar/TrayButton.svelte'
  import TrayMenu from './bar/TrayMenu.svelte'
  import Zones, { type On, type Open } from './bar/Zones.svelte'
  import { api, attempt } from './studio/store.svelte'
  import { nameOf, tongues as languages } from './tongue'
  import Words from './Words.svelte'
  import { theme } from './theme.svelte'
  import { tint } from './tint.svelte'

  connect(true)

  tint(() => !!bar.tint)
  const upright = $derived(bar.edge === 'left' || bar.edge === 'right')
  const list = $derived(apps())
  $effect(() => list.forEach((a) => wantIcon(a.path)))
  const channels = $derived((pc.faders?.choices ?? []).filter((c) => !/^(ha|light):/.test(c.id) && pc.volumes[c.id]))
  const lights = $derived((pc.faders?.choices ?? []).filter((c) => c.id.startsWith('light:') && pc.volumes[c.id]))
  $effect(() => {
    if (open?.what === 'light') untrack(() => (lookAtLights(), lookAtScreens()))
  })

  const has = (id: string) => [bar.start, bar.center, bar.end].some((zone) => zone.includes(id))
  const every = (seconds: number, read: () => void) => {
    read()
    const timer = setInterval(read, seconds * 1000)
    return () => clearInterval(timer)
  }
  $effect(() => (has('net') ? every(5, readLink) : undefined))
  $effect(() => (has('ai') ? every(30, readAi) : undefined))
  let open = $state<Open | null>(null)
  /** The pieces are being moved: those that aren't on the bar are in the panel. */
  const arranging = $derived(open?.what === 'pieces')
  let out = $state<HTMLElement>()
  let from: { getBoundingClientRect(): DOMRect } | undefined
  let panel = $state<HTMLElement>()
  let spot = $state({ x: 0, y: 0 })
  const chosen = $derived(open && 'path' in open ? list.find((a) => a.path === (open as { path: string }).path) : undefined)

  /** A window shown by the mouse passing by: it waits a moment before opening and before closing. */
  let passing: ReturnType<typeof setTimeout> | undefined
  const peeking = () => !!open && 'path' in open && !!open.peek
  function hover(el: Element | null, app?: App) {
    clearTimeout(passing)
    if (open && !peeking()) return
    passing = setTimeout(() => {
      if (el && app) {
        from = el
        open = { what: 'windows', path: app.path, peek: true }
      } else if (peeking()) shut()
    }, el && !open ? 400 : 250)
  }

  function show(e: Event, next: Open) {
    clearTimeout(passing)
    const same = open && JSON.stringify(open) === JSON.stringify(next)
    from = e.currentTarget as Element
    open = same ? null : next
    if (same) act({ t: 'back' })
  }
  /** The menu of an icon, above the panel with the icons. */
  let asked = $state<{ icon: TrayIcon; touch: Touch; items: MenuItem[]; x: number; y: number } | null>(null)
  let paper = $state<HTMLElement>()
  /** A menu of Nexus, in the same place. */
  let own = $state.raw<{ items: Item[]; x: number; y: number; reading?: boolean } | null>(null)
  /** Whether the menu of Windows waits for an answer; and which question is the last. */
  let waiting = false
  let offer = $state(0)
  /** A menu of Nexus. With a `path`, what Windows has for it comes right after. */
  async function offered(e: { clientX: number; clientY: number; shiftKey?: boolean }, items: Item[], path?: string) {
    const mine = ++offer
    asked = null
    const { clientX: x, clientY: y } = e
    own = { items, x, y, reading: !!path }
    if (!path) return
    const found = await shellMenu(path, !!e.shiftKey).catch(() => null)
    if (mine !== offer || !own) return closeShell()
    waiting = !!found
    // An installer installs, and Windows says it with its own word.
    const word = found?.find((m) => m.verb === 'open')?.name
    if (word && items[0]?.name === tr('Open')) items = [{ ...items[0], name: word }, ...items.slice(1)]
    own = { items: tidy([...items, divider, ...ofWindows(found ?? [], path, () => ((waiting = false), shut()))]), x, y }
  }
  $effect(() => {
    if (own || !waiting) return
    waiting = false
    closeShell()
  })
  const over = $derived(asked ?? own)
  let switching = $state<{ tasks: Task[]; on: number } | null>(null)
  /** While the app has the keyboard for its menu, the panel stays. Counts the questions. */
  let asking = $state(0)
  let turn = 0
  async function ask(e: { clientX: number; clientY: number }, icon: TrayIcon, touch: Touch) {
    const mine = ++turn
    const { clientX: x, clientY: y } = e
    asked = null
    asking++
    const answer = await askMenu(icon.id, touch).catch(() => null).finally(() => asking--)
    if (mine !== turn) return
    unmark()
    if (answer?.items) asked = { icon, touch, items: answer.items, x, y }
    else if (!answer?.stay) shut()
  }
  async function choose(path: [number, string][]) {
    if (!asked) return
    const { icon, touch, x, y } = asked
    asked = null
    asking++
    const done = await chooseMenu(icon.id, touch, path).catch(() => false).finally(() => asking--)
    // It changed in the meantime: here is the new one.
    if (done) shut()
    else ask({ clientX: x, clientY: y }, icon, touch)
  }
  function shut() {
    clearTimeout(passing)
    turn++
    asked = own = null
    open = null
    unmark()
  }
  /** Or the next touch would show the frame of the keyboard. */
  const unmark = () => (document.activeElement as HTMLElement | null)?.blur()
  let box = $state<HTMLElement>()
  /** Between a bar and its edge. */
  const gap = $derived(bar.look === 'fixed' ? 0 : 6)
  $effect(() => {
    void [bar.edge, theme.id]
    if (!box) return
    if (gone && !going) {
      // Only the edge, for the mouse to find.
      const { innerWidth: w, innerHeight: h } = window
      return shape([{ top: [0, 0, w, 1], bottom: [0, h - 1, w, 1], left: [0, 0, 1, h], right: [w - 1, 0, 1, h] }[bar.edge] as [number, number, number, number]])
    }
    const zones = [...box.querySelectorAll<HTMLElement>(':scope > .zone')]
    // While its pieces move the bar is whole.
    const parts = bar.look === 'pieces' && !arranging ? zones : [box]
    // While it moves, what counts is where it will be.
    const tell = () => {
      const seen = parts.filter((p) => p.childElementCount)
      type Place = [number, number, number, number]
      const { offsetLeft: x, offsetTop: y } = box!
      // Also while it slides in or out: the glass doesn't slide.
      const still = seen.map((p): Place => [p === box ? x : x + p.offsetLeft, p === box ? y : y + p.offsetTop, p.offsetWidth, p.offsetHeight])
      shape(gap && !bar.hide ? seen.map((p): Place => { const r = p.getBoundingClientRect(); return [r.x, r.y, r.width, r.height] }) : [], still)
    }
    const watch = new ResizeObserver(tell)
    for (const one of [box, ...zones]) watch.observe(one)
    // Music starts and ends without the size of the zone changing first.
    const inside = new MutationObserver(tell)
    for (const zone of zones) inside.observe(zone, { childList: true })
    return () => (watch.disconnect(), inside.disconnect())
  })
  /** The bar that hides: whether the mouse is on it, or was a moment ago. */
  let near = $state(false)
  let leaving: ReturnType<typeof setTimeout> | undefined
  const gone = $derived(bar.hide && !near && !open && !over && !arranging)
  function reach(there: boolean) {
    clearTimeout(leaving)
    leaving = setTimeout(() => (near = there), there ? 90 : 700)
  }
  /** Still to be seen: it's leaving. */
  let going = $state(false)
  $effect(() => {
    if (!gone) return void (going = false)
    going = true
    const timer = setTimeout(() => (going = false), 200)
    return () => clearTimeout(timer)
  })
  let startKey = $state<HTMLElement>()
  // The Win key, and Win+R for a command: the program calls it after bringing the bar to the front.
  Object.assign(window, {
    nexusStart: (run: boolean, bare = false) => {
      if (open?.what === 'start' && !!open.run === run && !!open.bare === bare) {
        shut()
        return act({ t: 'back' })
      }
      asked = null
      from = startKey
      open = { what: 'start', run, bare }
    },
    /** Win+X, Win+A, Win+N, Win+T and Win+B. */
    nexusKey: (what: 'power' | 'quick' | 'notices' | 'apps' | 'tray') => {
      clearTimeout(passing)
      const same = what === 'power' ? !!own : open?.what === what
      shut()
      if (same) return act({ t: 'back' })
      if (what === 'power') {
        const r = (startKey ?? box)!.getBoundingClientRect()
        return void offered({ clientX: r.left, clientY: bar.edge === 'top' ? r.bottom : r.top }, startItems())
      }
      if (what === 'quick' || what === 'notices') {
        from = [...(box?.querySelectorAll('[data-zone="end"] button') ?? [])].at(-1) ?? box
        return void (open = { what })
      }
      reach(true)
      document.documentElement.classList.add('keys')
      const first = (where: string) => box?.querySelector<HTMLElement>(`${where} button`)
      ;(first(what === 'apps' ? '.apps' : '.icons') ?? first(what === 'apps' ? '.zone' : '[data-zone="end"]'))?.focus()
    },
    /** Alt+Tab, at every step; nothing when it's over. */
    nexusSwitch: (now: typeof switching) => {
      if (now) {
        clearTimeout(passing)
        asked = own = null
        switching = now
        from = box
        if (open?.what !== 'switch') open = { what: 'switch' }
      } else if (open?.what === 'switch') shut()
    },
    /** Win+Q: the selected text, empty without a selection; `null` if the bar was already in front. */
    nexusAsk: (about: string | null) => {
      if (about === null) {
        shut()
        return act({ t: 'back' })
      }
      asked = null
      clearTimeout(passing)
      from = box
      open = { what: 'start', about }
    },
    /** Win+Shift+Q: a piece of the screen. */
    nexusLook: (picture: string) => {
      asked = null
      clearTimeout(passing)
      from = box
      open = { what: 'start', picture }
    },
    /** What happened, for a moment. */
    nexusSay: (text: string) => {
      if (open) return
      said = text
      from = box
      open = { what: 'said' }
    },
    nexusClips: () => {
      if (open?.what === 'clips') {
        shut()
        return act({ t: 'back' })
      }
      asked = null
      clearTimeout(passing)
      from = box
      open = { what: 'clips' }
    },
    /** Win+1 to Win+9: opens the app, or goes from one of its windows to the next. */
    nexusApp: (at: number) => {
      const app = list[at]
      shut()
      if (!app) return act({ t: 'back' })
      if (!app.tasks.length) return act({ t: 'launch', path: app.path })
      const now = app.tasks.findIndex((t) => t.active)
      const next = app.tasks[(now + 1) % app.tasks.length]
      act({ t: app.tasks.length > 1 && now >= 0 ? 'show' : 'toggle', id: next.id })
    },
  })
  $effect(() => bar.notices?.forEach((n) => n.path && wantIcon(n.path)))
  const ago = new Intl.RelativeTimeFormat(locale, { numeric: 'auto', style: 'short' })
  function age(when: number) {
    // Read again every minute.
    void clock.time
    const minutes = Math.round((when - Date.now()) / 60_000)
    if (minutes > -60) return ago.format(Math.min(0, minutes), 'minute')
    return minutes > -1440 ? ago.format(Math.round(minutes / 60), 'hour') : ago.format(Math.round(minutes / 1440), 'day')
  }
  $effect(() => {
    if (open && 'path' in open && !chosen) open = null
  })
  /** In the middle of the screen. */
  const middling = $derived((open?.what === 'start' && (bar.search || !!open.run || open.about !== undefined || !!open.picture)) || open?.what === 'clips' || open?.what === 'switch')
  /** Next to what was touched, without going out of the window. */
  function settle() {
    if (!panel || !from) return tellRoom()
    const a = from.getBoundingClientRect()
    const [w, h] = [panel.offsetWidth, panel.offsetHeight]
    const keep = (at: number, size: number, all: number) => Math.max(gap || 8, Math.min(at, all - size - (gap || 8)))
    const { innerWidth: W, innerHeight: H } = window
    if (middling) {
      // The window begins from the edge of the bar and doesn't reach the other one.
      const { width: sw, height: sh } = window.screen
      const x = { top: (W - w) / 2, bottom: (W - w) / 2, left: (sw - w) / 2, right: W - (sw + w) / 2 }[bar.edge]
      const low = open?.what === 'switch' ? (sh - h) / 2 : sh * 0.24
      const y = { top: low, bottom: H - sh + low, left: low - (sh - H) / 2, right: low - (sh - H) / 2 }[bar.edge]
      spot = { x: Math.round(x), y: Math.round(y) }
      return tellRoom()
    }
    spot = upright
      ? { x: bar.edge === 'left' ? gap + 56 + 8 : W - gap - 56 - 8 - w, y: keep(a.top + a.height / 2 - h / 2, h, H) }
      : { x: keep(a.left + a.width / 2 - w / 2, w, W), y: bar.edge === 'top' ? gap + 40 + 8 : H - gap - 40 - 8 - h }
    tellRoom()
  }
  let corner = $state({ x: 0, y: 0 })
  function tellRoom() {
    const all: [number, number, number, number][] = []
    if (panel && from) all.push([spot.x, spot.y, panel.offsetWidth, panel.offsetHeight])
    if (paper && over) {
      const [w, h] = [paper.offsetWidth, paper.offsetHeight]
      const { innerWidth: W, innerHeight: H } = window
      // At the mouse, but never on the bar.
      const thick = gap + (upright ? 56 : 40) + 8
      const side = (edge: string) => (bar.edge === edge ? thick : gap || 8)
      const fit = (at: number, size: number, all: number, low: number, high: number) => Math.max(low, Math.min(at, all - size - high))
      const [x, y] = [fit(over.x, w, W, side('left'), side('right')), fit(over.y, h, H, side('top'), side('bottom'))]
      corner = { x, y }
      all.push([x, y, w, h])
    }
    room(all)
  }
  $effect(() => {
    void [over, bar.edge, gap, theme.id]
    if (!paper) return untrack(tellRoom)
    const watch = new ResizeObserver(tellRoom)
    watch.observe(paper)
    return () => watch.disconnect()
  })
  $effect(() => {
    void [open, bar.edge, gap, theme.id]
    if (!panel) return untrack(tellRoom)
    const watch = new ResizeObserver(settle)
    watch.observe(panel)
    tick().then(settle)
    return () => watch.disconnect()
  })

  function menu(e: MouseEvent, next: Open) {
    e.preventDefault()
    e.stopPropagation()
    show(e, next)
    // The bar itself is as long as the screen: what counts is where the mouse is.
    if (next.what === 'blank') from = { getBoundingClientRect: () => new DOMRect(e.clientX, e.clientY, 0, 0) }
  }
  /** An icon on the bar itself: no other panel has to stay open. */
  function icon(e: MouseEvent, icon: TrayIcon, touch: Touch) {
    open = null
    ask(e, icon, touch)
  }
  /** Why it can't listen. The bar isn't in front, so it goes away by itself. */
  let trouble = $state<string | null>(null)
  let speaking: Element | undefined
  function dictate(e: Event, start: boolean) {
    shut()
    speaking = e.currentTarget as Element
    if (start && pc.volumes.mic?.muted) return complain(tr('The PC’s microphone is muted'))
    act({ t: 'dictate', on: start })
  }
  function complain(why: string) {
    if (open || !speaking) return
    trouble = why
    from = speaking
    speaking = undefined
    open = { what: 'dictate' }
  }
  $effect(() => {
    const { why, stage } = bar.voice
    if (why) untrack(() => complain(why))
    // The next one may be dictated from another bar.
    if (stage === 'off') speaking = undefined
  })
  $effect(() => {
    if (open?.what !== 'dictate') return void (trouble = null)
    if (!trouble) return
    const timer = setTimeout(shut, 6000)
    return () => clearTimeout(timer)
  })
  let said = $state('')
  $effect(() => {
    if (open?.what !== 'said' || !said) return
    const timer = setTimeout(shut, 3500)
    return () => clearTimeout(timer)
  })
  async function change(what: { tongue: string } | { words: boolean }) {
    const now = await attempt(api<{ bar: object }>('bar'))
    if (now) attempt(api('bar', 'PUT', { ...now.bar, ...what }))
  }
  const startItems = () => {
    readUser()
    const start = (run: boolean) => () => ((from = startKey ?? box), (open = { what: 'start', run, bare: !run }))
    return ofStart(start(false), start(true), canPower)
  }
  /** What Windows has with the right click on the same thing. */
  async function menuOf(e: MouseEvent, id: string, app?: App) {
    e.preventDefault()
    e.stopPropagation()
    open = null
    const at = { clientX: e.clientX, clientY: e.clientY }
    if (id === 'notices') return offered(at, ofNotices((await readQuick().catch(() => null))?.quiet ?? null))
    offered(at, id === 'start' ? startItems() : id === 'volume' ? ofVolume() : id === 'net' ? ofNet() : id === 'clock' ? ofClock() : app ? ofWindow(app.tasks.find((t) => t.active) ?? app.tasks[0]) : [])
  }
  /** The last files of the app, and what it can do. */
  let lists = $state.raw<Jump[]>([])
  const chosenPath = $derived(open?.what === 'menu' ? open.path : '')
  $effect(() => {
    const path = chosenPath
    lists = []
    if (!path) return
    const window = untrack(() => chosen?.tasks[0]?.id ?? null)
    jumps(path, window).then((all) => {
      if (chosenPath !== path) return
      all.forEach((j) => j.file && wantIcon(j.path))
      lists = all
    }, () => {})
  })
  /** The languages of the keyboard. */
  let spoken = $state.raw<Tongue[]>([])
  $effect(() => {
    if (open?.what === 'keys') tongues().then((all) => (spoken = all), () => {})
  })
  /** Do not disturb. */
  let quiet = $state<boolean | null>(null)
  $effect(() => {
    if (open?.what === 'notices') readQuick().then((now) => (quiet = now?.quiet ?? null), () => {})
  })
  const on: On = { show, menu, about: menuOf, icon, shut, dictate, hover }
  function escape() {
    if (over) return (asked = own = null)
    shut()
    act({ t: 'back' })
  }
  const arrange = new Arranger({
    now: () => bar, box: () => box, out: () => out, upright: () => upright,
    async save(layout) {
      Object.assign(bar, layout)
      const now = await api<{ bar: object }>('bar').catch(() => null)
      if (now) attempt(api('bar', 'PUT', { ...now.bar, ...layout }))
    },
  })
  const unused = $derived(Object.keys(modules).filter((id) => !ZONES.some((z) => (arrange.layout ?? bar)[z].includes(id))))
  /** The city of the weather is being changed. */
  let moving = $state(false)
  $effect(() => {
    if (open?.what !== 'weather') moving = false
  })
  async function live(e: SubmitEvent) {
    e.preventDefault()
    const city = String(new FormData(e.currentTarget as HTMLFormElement).get('city')).trim()
    const now = city && (await attempt(api<{ bar: object }>('bar')))
    if (!now) return
    await attempt(api('bar', 'PUT', { ...now.bar, city }))
    moving = false
  }
  /** The menu of a notification. */
  function about(e: MouseEvent, n: NonNullable<typeof bar.notices>[number]) {
    e.preventDefault()
    e.stopPropagation()
    const same = (bar.notices ?? []).filter((o) => o.app === n.app)
    offered(e, [
      ...(n.path ? [{ icon: 'fa-arrow-up-right-from-square', name: tr('Open {0}', n.app), run: () => pick(() => (act({ t: 'launch', path: n.path }), act({ t: 'dismiss', id: n.id }))) }] : []),
      { icon: 'fa-copy', name: tr('Copy the text'), run: () => void navigator.clipboard.writeText([n.title, n.text].filter(Boolean).join('\n')) },
      { icon: 'fa-xmark', name: tr('Remove'), run: () => act({ t: 'dismiss', id: n.id }) },
      ...(same.length > 1 ? [{ icon: 'fa-broom', name: tr('Remove all those of {0}', n.app), run: () => same.forEach((o) => act({ t: 'dismiss', id: o.id })) }] : []),
    ])
  }
  function pick(run: () => void) {
    run()
    shut()
  }
</script>

{#snippet where()}
  <form class="city" onsubmit={live}>
    <input name="city" value={bar.city} maxlength="80" autocomplete="off" spellcheck="false" placeholder={tr('Your city')} aria-label={tr('City of the weather')} {@attach (e) => (e as HTMLInputElement).focus()} />
    <button type="submit">OK</button>
  </form>
  <small>{tr('The city name is sent to open-meteo.com.')}</small>
{/snippet}

<svelte:document onpointerenter={() => reach(true)} onpointerleave={() => reach(false)} />
<svelte:window onpointermove={arrange.move} onpointerup={arrange.up} onpointercancel={arrange.up} onblur={() => (document.documentElement.classList.remove('keys'), asking || shut())} oncontextmenu={(e) => e.preventDefault()} onkeydown={(e) => e.key === 'Escape' && escape()} onpointerdown={(e) => (document.documentElement.classList.remove('keys'), over && !paper?.contains(e.target as Node) && (asked = own = null))} />


<Zones {on} away={gone} bind:box bind:startKey opened={open?.what} edit={arranging ? arrange : undefined}>
  {#if arranging}<button class="done" onclick={() => (shut(), act({ t: 'back' }))}><i class="fa-solid fa-check"></i>{#if !upright}{tr('Done')}{/if}</button>{/if}
</Zones>

{#if open}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class={['panel', open.what, { center: middling }]} onpointerenter={() => clearTimeout(passing)} onpointerleave={() => hover(null)} bind:this={panel} style:left="{spot.x}px" style:top="{spot.y}px">
    {#if open.what === 'volume'}
      <header><h2>{tr('Volume')}</h2>
        {#if pc.outputs.length > 1}<select aria-label={tr('Audio output')} value={pc.outputs.find(([, name]) => name === pc.output)?.[0]} onchange={(e) => playFrom(e.currentTarget.value)}>{#each pc.outputs as [id, name] (id)}<option value={id}>{name}</option>{/each}</select>
        {:else}<span>{pc.output ?? ''}</span>{/if}
      </header>
      {#each channels as c (c.id)}
        {const v = $derived(pc.volumes[c.id])}
        <div class={['channel', { off: v.muted || !v.active }]}>
          <button onclick={() => mute(c.id)} aria-label={tr('Mute {0}', c.name)} aria-pressed={v.muted}>
            {#if v.muted}<i class="fa-solid fa-volume-xmark"></i>{:else}<Icon icon={c.icon} />{/if}
          </button>
          <span class="name">{c.name}</span>
          <input
            type="range" min="0" max="100" value={v.level ?? 0} aria-label={c.name} style:--v="{v.level ?? 0}%"
            oninput={(e) => dragVolume(c.id, e.currentTarget.valueAsNumber)} onchange={() => endDrag(c.id)} onwheel={(e) => wheel(e, c.id)}
          />
          <b>{v.level ?? '–'}</b>
        </div>
      {/each}
    {:else if open.what === 'light'}
      <header><h2>{tr('Displays')}</h2></header>
      {#if lights.length > 2}<div class="display">{@render level('light:*', tr('All'))}</div>{/if}
      {#each pc.power.screens as s (s.id)}
        <div class={['display', { away: s.off }]}>
          <div class="what">
            <b title={s.name}>{s.name}</b>
            <button class={{ on: s.black }} aria-pressed={s.black} onclick={() => coverScreen(s.id, !s.black)} aria-label={tr('Only black: {0}', s.name)} title={tr('Only cover it in black: for monitors that lose their windows, or don’t turn on again')}>{tr('Black')}</button>
            <button class="power" role="switch" aria-checked={!s.off} aria-label={s.name} title={s.off ? tr('Turn it on') : tr('Turn it off')} onclick={() => turnScreen(s.id, s.off)}><i class="fa-solid fa-power-off"></i>{s.off ? tr('Off') : tr('On')}</button>
          </div>
          {#if !s.off && pc.volumes[`light:${s.id}`]}{@render level(`light:${s.id}`, '')}{/if}
        </div>
      {/each}
      <small class="note">{tr('The windows stay where they are. A click on a black screen turns it on.')}</small>
      <button class="line" onclick={() => pick(() => act({ t: 'dim' }))}><i class="fa-solid fa-moon"></i>{tr('Turn them all off')}</button>
    {:else if open.what === 'weather'}
      {#if pc.weather[bar.city]}<Forecast city={bar.city} now={pc.weather[bar.city]} />
        {#if moving}{@render where()}{:else}<button class="line" onclick={() => (moving = true)}><i class="fa-solid fa-location-dot"></i>{tr('Change city')}</button>{/if}
      {:else}
        {#if bar.city}<p>{tr('No weather for {0}, for now', bar.city)}</p>{/if}
        {@render where()}
      {/if}
    {:else if open.what === 'battery'}
      <header><h2>{tr('Batteries')}</h2></header>
      {#each pc.batteries as b (b.id)}<Meter icon={b.icon} name={b.name} value={b.level} charging={b.charging} />{/each}
    {:else if open.what === 'stats'}
      <Meter icon="fa-solid fa-microchip" name="CPU" value={pc.stats.cpu} />
      <Meter icon="fa-solid fa-display" name="GPU" value={pc.stats.gpu} />
      <Meter icon="fa-solid fa-memory" name="RAM" value={pc.stats.ram} />
      {#if pc.stats.gpu_temp !== null}<Meter icon="fa-solid fa-temperature-half" name={tr('GPU temperature')} value={pc.stats.gpu_temp} unit="°" part={null} />{/if}
      <button class="line" onclick={() => pick(() => act({ t: 'launch', path: 'taskmgr.exe' }))}><i class="fa-solid fa-chart-line"></i>{tr('Task Manager')}</button>
    {:else if open.what === 'start'}{#key open.about ?? open.picture}<Start onclose={shut} center={middling} run={open.run} bare={open.bare} about={open.about} cut={open.picture} onmenu={offered} />{/key}
    {:else if open.what === 'tray'}
      {#each bar.tray ?? [] as icon (icon.id)}
        <div class="window">
          <TrayButton {icon} named touched={ask} />
          <button class={['x', { on: kept(icon) }]} onclick={() => toggleIcon(icon)} aria-label={tr('Always visible: {0}', icon.name)} aria-pressed={kept(icon)} title={tr('Always visible')}><i class="fa-solid fa-thumbtack"></i></button>
        </div>
      {/each}
    {:else if open.what === 'notices'}
      <header>
        <h2>{tr('Notifications')}</h2>
        {#if quiet !== null}<button class={['all', 'calm', { quiet }]} aria-pressed={quiet} title={tr('Do not disturb')} aria-label={tr('Do not disturb')} onclick={() => ((quiet = !quiet), act({ t: 'quiet', on: quiet }))}><i class="fa-solid {quiet ? 'fa-bell-slash' : 'fa-bell'}"></i></button>{/if}
        {#if bar.notices?.length}<button class="all" onclick={() => act({ t: 'dismiss', id: null })}>{tr('Clear all')}</button>{/if}
      </header>
      {#if !bar.notices}
        <p>{tr('Windows doesn’t let Nexus read the notifications.')}</p>
        <button class="line" onclick={() => pick(() => act({ t: 'launch', path: 'ms-settings:privacy-notifications' }))}><i class="fa-solid fa-gear"></i>{tr('Open the Windows settings')}</button>
      {/if}
      {#each bar.notices ?? [] as n (n.id)}
        <div class="notice" role="presentation" oncontextmenu={(e) => about(e, n)}>
          <button class="body" disabled={!n.path} onclick={() => pick(() => (act({ t: 'launch', path: n.path }), act({ t: 'dismiss', id: n.id })))}>
            <small>{#if icons[n.path]}<img src={icons[n.path]} alt="" />{/if}{n.app}<time>{age(n.when)}</time></small>
            <b>{n.title}</b>
            {#if n.text}<span>{n.text}</span>{/if}
          </button>
          <button class="x" onclick={() => act({ t: 'dismiss', id: n.id })} aria-label={tr('Remove {0}', n.title)}><i class="fa-solid fa-xmark"></i></button>
        </div>
      {:else}{#if bar.notices}<p>{tr('Nothing new')}</p>{/if}{/each}
    {:else if open.what === 'net'}<Net onclose={shut} />
    {:else if open.what === 'quick'}<Quick onclose={shut} />
    {:else if open.what === 'keys'}
      {#each spoken as t (t.id)}<button class={['line', { on: t.on }]} onclick={() => pick(() => (act({ t: 'speak', id: t.id }), act({ t: 'back' })))}><b class="short">{t.short}</b><span>{t.name}</span></button>{/each}
      <button class="line" onclick={() => pick(() => act({ t: 'launch', path: 'ms-settings:regionlanguage' }))}><i class="fa-solid fa-gear"></i>{tr('Language and region')}</button>
    {:else if open.what === 'ai'}<Ai />
    {:else if open.what === 'clips'}<Clips onclose={shut} {age} onmenu={offered} />
    {:else if open.what === 'switch' && switching}<Switch tasks={switching.tasks} on={switching.on} {spot} />
    {:else if open.what === 'pieces'}
      <div class="out" bind:this={out} role="group" aria-label={tr('Not on the bar')}>
        <p>{tr('Drag the pieces along the bar, or here to take them off.')}</p>
        {#each unused as id (id)}
          <button class={{ held: arrange.held === id }} onpointerdown={(e) => arrange.down(e, id)} onclick={() => unused.includes(id) && arrange.add(id, home(id))} aria-label={tr('Add {0}', modules[id][0])}><i class="fa-solid {modules[id][1]}"></i>{modules[id][0]}</button>
        {:else}<small>{tr('Everything is on the bar.')}</small>{/each}
      </div>
    {:else if open.what === 'said'}<p role="status">{said}</p>
    {:else if open.what === 'shot'}
      <button class="line" onclick={() => pick(() => act({ t: 'shot', film: false }))}><i class="fa-solid fa-camera"></i>{tr('Picture of the screen')}</button>
      <button class="line" onclick={() => pick(() => act({ t: 'shot', film: true }))}><i class="fa-solid fa-video"></i>{tr('Video of the screen')}</button>
      <button class="line" onclick={() => pick(() => act({ t: 'take', color: false }))}><i class="fa-solid fa-font"></i>{tr('Copy text from the screen')}</button>
      <button class="line" onclick={() => pick(() => act({ t: 'take', color: true }))}><i class="fa-solid fa-eye-dropper"></i>{tr('Pick a color from the screen')}</button>
      <button class="line" onclick={() => pick(() => act({ t: 'launch', path: 'shell:Screenshots' }))}><i class="fa-solid fa-folder-open"></i>{tr('Open the folder of the pictures')}</button>
    {:else if open.what === 'awake'}
      <header><h2>{tr('Keep the PC awake')}</h2></header>
      <p>{pc.power.awake === null ? tr('It doesn’t sleep and the screens stay on, whatever Windows says.') : pc.power.awake ? tr('Until {0}', new Date(pc.power.awake).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })) : tr('Until you turn it off.')}</p>
      {#each [[30, tr('30 minutes')], [60, tr('1 hour')], [120, tr('2 hours')], [0, tr('Always')]] as const as [minutes, name] (minutes)}
        <button class={['line', { on: minutes === 0 && pc.power.awake === 0 }]} onclick={() => pick(() => keepAwake(minutes))}><i class="fa-solid {minutes ? 'fa-hourglass-half' : 'fa-infinity'}"></i>{name}</button>
      {/each}
      {#if pc.power.awake !== null}<button class="line" onclick={() => pick(() => keepAwake(null))}><i class="fa-solid fa-moon"></i>{tr('It can sleep again')}</button>{/if}
    {:else if open.what === 'scenes'}<Scenes onclose={shut} />
    {:else if open.what === 'phone'}<Phone onclose={shut} />
    {:else if open.what === 'dictate'}
      {#if trouble}<p role="alert">{trouble}</p>
      {:else}
        <header><h2>{tr('Language you speak')}</h2></header>
        <select value={bar.tongue} aria-label={tr('Language you speak')} onchange={(e) => (change({ tongue: e.currentTarget.value }), shut(), act({ t: 'back' }))}>
          <option value="">{tr('The one of Nexus')}</option>
          {#each languages as tag (tag)}<option value={tag}>{nameOf(tag, locale)}</option>{/each}
        </select>
        <p>{tr('It needs its keyboard in Windows.')}</p>
      {/if}
    {:else if open.what === 'using'}
      <header><h2>{tr('In use now')}</h2></header>
      {#each bar.using as u (u.path)}
        <div class="line user">{#if icons[u.path]}<img src={icons[u.path]} alt="" />{:else}<i class="fa-solid fa-window-maximize"></i>{/if}<span>{u.name}</span>{#if u.microphone}<i class="fa-solid fa-microphone" title={tr('Microphone')}></i>{/if}{#if u.camera}<i class="fa-solid fa-video" title={tr('Camera#PC')}></i>{/if}</div>
      {:else}<p>{tr('No app is using them')}</p>{/each}
      <button class="line" onclick={() => pick(() => act({ t: 'launch', path: 'ms-settings:privacy-microphone' }))}><i class="fa-solid fa-gear"></i>{tr('Microphone permissions')}</button>
      <button class="line" onclick={() => pick(() => act({ t: 'launch', path: 'ms-settings:privacy-webcam' }))}><i class="fa-solid fa-gear"></i>{tr('Camera permissions')}</button>
    {:else if open.what === 'desks'}
      {#each bar.desks.names as _, at (at)}
        <div class="window">
          <button class={['line', { on: at === bar.desks.now }]} onclick={() => pick(() => act({ t: 'desk', at }))}><i class="fa-solid fa-clone"></i><span>{deskName(at)}</span></button>
          {#if bar.desks.names.length > 1}<button class="x" onclick={() => pick(() => act({ t: 'closedesk', at }))} aria-label={tr('Close {0}', deskName(at))} title={tr('Close it: its windows go to the one next to it')}><i class="fa-solid fa-xmark"></i></button>{/if}
        </div>
      {/each}
      <button class="line" onclick={() => pick(() => act({ t: 'newdesk' }))}><i class="fa-solid fa-plus"></i>{tr('New desktop')}</button>
    {:else if open.what === 'media'}
      <div class="track"><Player /></div>
      <button class={['sing', { shown: bar.words }]} aria-pressed={!!bar.words} aria-label={tr('Lyrics')} title={bar.words ? tr('Hide the lyrics') : tr('Show the lyrics: title and artist are sent to lrclib.net')} onclick={() => change({ words: !bar.words })}><i class="fa-solid fa-align-center"></i></button>
      {#if bar.words}<div class="lines"><Words /></div>{/if}
    {:else if open.what === 'clock'}<Agenda />
    {:else if open.what === 'windows' && chosen}
      <Peek app={chosen} {spot} onpick={shut} />
    {:else if open.what === 'menu' && chosen}
      {const app = $derived(chosen)}
      {#each lists as j, i (i)}
        {#if j.group !== lists[i - 1]?.group || j.file !== lists[i - 1]?.file}<h3>{j.file ? tr('Lately') : j.group || tr('What it can do')}</h3>{/if}
        <button class="line" title={j.path} onclick={() => pick(() => jump(app.path, app.tasks[0]?.id ?? null, j))}>{#if j.file && icons[j.path]}<img src={icons[j.path]} alt="" />{:else}<i class="fa-solid {j.file ? 'fa-file' : 'fa-arrow-right'}"></i>{/if}<span>{j.name}</span></button>
      {/each}
      {#if lists.length}<hr />{/if}
      <button class="line" onclick={() => pick(() => act({ t: 'launch', path: app.path }))}><i class="fa-solid fa-plus"></i>{app.tasks.length ? tr('New window') : tr('Open')}</button>
      {#if /^[a-z]:\\/i.test(app.path)}
        <button class="line" onclick={() => pick(() => act({ t: 'run', text: app.path, admin: true }))}><i class="fa-solid fa-shield-halved"></i>{tr('Run as administrator')}</button>
        <button class="line" onclick={() => pick(() => act({ t: 'reveal', path: app.path }))}><i class="fa-solid fa-folder-open"></i>{tr('Open its folder')}</button>
      {/if}
      <button class="line" onclick={() => pick(() => (togglePin(app), act({ t: 'back' })))}><i class="fa-solid {app.pin ? 'fa-link-slash' : 'fa-thumbtack'}"></i>{app.pin ? tr('Remove from the bar') : tr('Keep on the bar')}</button>
      {#if app.tasks.length && bar.sends}
        {#each bar.desks.names as _, at (at)}
          {#if at !== bar.desks.now}<button class="line" onclick={() => pick(() => app.tasks.forEach((t) => act({ t: 'send', id: t.id, at })))}><i class="fa-solid fa-clone"></i><span>{tr('Move to {0}', deskName(at))}</span></button>{/if}
        {/each}
      {/if}
      {#if app.tasks.length}
        <button class="line" onclick={() => pick(() => app.tasks.forEach((t) => act({ t: 'close', id: t.id })))}><i class="fa-solid fa-xmark"></i>{app.tasks.length > 1 ? tr('Close all windows') : tr('Close#window')}</button>
      {/if}
      <button class="line" onclick={(e) => offered(e, app.tasks.length === 1 ? [...ofWindow(app.tasks[0])] : app.tasks.length ? app.tasks.slice(0, 1).map(ending) : [], app.path)}><i class="fa-solid fa-ellipsis"></i>{tr('More…')}</button>
    {:else}
      <button class="line" onclick={() => ((from = box), (open = { what: 'pieces' }))}><i class="fa-solid fa-arrows-left-right"></i>{tr('Move the pieces')}</button>
      <button class="line" onclick={() => pick(() => act({ t: 'studio', page: 'bar' }))}><i class="fa-solid fa-sliders"></i>{tr('Change the bar')}</button>
      <button class="line" onclick={() => pick(() => act({ t: 'studio' }))}><i class="fa-solid fa-gear"></i>{tr('Open the Studio')}</button>
      <button class="line" onclick={() => pick(() => act({ t: 'launch', path: 'taskmgr.exe' }))}><i class="fa-solid fa-chart-line"></i>{tr('Task Manager')}</button>
    {/if}
  </div>
{/if}
{#if asked}
  <div class="panel paper" bind:this={paper} style:left="{corner.x}px" style:top="{corner.y}px"><TrayMenu icon={asked.icon} items={asked.items} {choose} /></div>
{:else if own}
  <div class="panel paper" bind:this={paper} style:left="{corner.x}px" style:top="{corner.y}px">
    {#key offer}<Context items={own.items} reading={own.reading} close={() => (own = null)} />{/key}
  </div>
{/if}

<Levels {gap} />

{#snippet level(id: string, name: string)}
  {const now = $derived(pc.volumes[id]?.level ?? 0)}
  <div class="level">
    <span title={tr('Brightness')}>{#if name}{name}{:else}<i class="fa-solid fa-sun"></i>{/if}</span>
    <input type="range" min="0" max="100" value={now} aria-label={tr('Brightness')} style:--v="{now}%" oninput={(e) => dragVolume(id, e.currentTarget.valueAsNumber)} onchange={() => endDrag(id)} onwheel={(e) => wheel(e, id)} />
    <b>{now}</b>
  </div>
{/snippet}

<style>
  :global(html), :global(body) { background: transparent; font-size: 13px; }
  /* Windows blurs what is behind, with its own corners. */
  :global(:root.real) { --sheet: transparent; }
  :global(:root.real) :is(.panel, .notices header, :global(.floating, .pieces .zone)) { border-radius: 8px; }
  :global(:root.real) :is(.panel.paper, .notices header) { background: rgb(38 48 68 / 0.6); backdrop-filter: blur(24px); }
  .notices header { position: sticky; top: -14px; margin: -14px -14px 0; padding: 14px 14px 8px; background: var(--sheet); }
  .net.panel { width: 340px; }
  .ai.panel { width: 300px; }
  button { border-radius: 7px; }
  .done { height: 26px; align-self: center; margin-left: 6px; padding: 0 10px; display: flex; align-items: center; justify-content: center; gap: 7px; background: var(--gold); color: var(--ink); font-weight: 600; }
  .panel { position: fixed; width: 260px; max-height: calc(100vh - 56px); overflow-y: auto; scrollbar-width: none; padding: 14px; border-radius: 12px; background: var(--sheet); border: 1px solid var(--s3); }
  .volume.panel { width: 330px; }
  .media.panel { display: block; width: 330px; padding: 4px; }
  .track { height: 114px; }
  .track :global(.text > b) { padding-right: 26px; }
  .sing { position: absolute; top: 10px; right: 10px; width: 28px; height: 28px; border-radius: 7px; font-size: 13px; color: var(--dim); }
  .sing:hover { background: var(--s2); }
  .sing.shown { color: var(--gold); }
  .lines { height: 170px; margin: 2px 9px 9px; border-top: 1px solid var(--s3); text-align: center; font-size: 15px; font-weight: 600; --sung: var(--gold); }
  .clock.panel { width: 300px; }
  .weather.panel { width: 330px; }
  .volume select { min-width: 0; max-width: 220px; height: 30px; padding: 0 8px; border-radius: 8px; background: var(--s2); border: 1px solid var(--s3); color: var(--tx); font: inherit; }
  .pieces.panel { width: 420px; }
  .out { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; min-height: 60px; }
  .out p { width: 100%; margin-bottom: 4px; color: var(--dim); }
  .out button { height: 32px; padding: 0 12px; display: flex; align-items: center; gap: 8px; background: var(--s2); cursor: grab; touch-action: none; }
  .out button:hover { background: var(--s3); }
  .out i { width: 16px; text-align: center; color: var(--blue); }
  .out .held { outline: 2px solid var(--gold); outline-offset: -2px; }
  .out small { color: var(--dim); }
  .city { display: flex; gap: 8px; margin: 4px 0 8px; }
  .city input { flex: 1; min-width: 0; height: 36px; padding: 0 12px; border-radius: 8px; background: var(--s2); border: 1px solid var(--s3); color: var(--tx); font: inherit; outline: none; }
  .city input:focus { border-color: var(--blue); }
  .city button { padding: 0 14px; border-radius: 8px; background: var(--gold); color: var(--ink); font-weight: 600; }
  .weather small { font-size: 11px; color: var(--dim); }
  .weather p { color: var(--dim); margin-bottom: 8px; }
  .light.panel { width: 320px; padding: 14px 8px 8px; }
  .display { margin: 0 6px 6px; padding: 8px 10px; border-radius: 9px; background: var(--s2); }
  .display.away b { color: var(--dim); }
  .what { display: flex; align-items: center; gap: 6px; }
  .what b { flex: 1; min-width: 0; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .what button { height: 28px; min-width: 28px; color: var(--dim); }
  .what button:not(.power) { padding: 0 9px; font-size: 12px; }
  .what button:hover { background: var(--s3); }
  .what .on, .what [aria-checked='true'] { color: var(--gold); }
  .what .power { display: flex; align-items: center; justify-content: center; gap: 7px; min-width: 84px; background: var(--s3); }
  .level { display: grid; grid-template-columns: auto 1fr 26px; gap: 10px; align-items: center; height: 30px; color: var(--dim); }
  .level b { text-align: right; font-weight: 500; font-variant-numeric: tabular-nums; color: var(--tx); }
  .stats.panel, .battery.panel { display: grid; gap: 12px; }
  .windows, .menu, .blank, .desks, .shot { padding: 6px; }
  .panel.switch { width: max-content; max-width: min(1340px, 92vw); max-height: 70vh; padding: 10px; }
  .line.bad, .line.bad i { color: var(--bad); }
  .paper .line:hover { background: var(--s3); }
  :is(.scenes, .phone).panel { padding: 8px; }
  .awake.panel { padding: 14px 8px 8px; }
  :is(.awake, .light) header { padding: 0 8px; }
  .awake p, .note { display: block; padding: 0 8px 8px; font-size: 12px; line-height: 1.4; color: var(--dim); }
  .note { padding-top: 6px; }
  .dictate.panel { width: 280px; padding: 14px 16px; }
  .dictate select { width: 100%; height: 36px; margin: 6px 0 8px; padding: 0 10px; border-radius: 8px; background: var(--s2); border: 1px solid var(--s3); color: var(--tx); font: inherit; }
  .dictate p { font-size: 12px; line-height: 1.4; color: var(--dim); }
  .dictate [role='alert'] { font-size: 13px; color: var(--tx); }
  .using.panel { padding: 14px 8px 8px; }
  .using header { padding: 0 8px 6px; }
  .using p { padding: 0 8px 8px; color: var(--dim); }
  .user img { width: 18px; height: 18px; }
  .user span { flex: 1; }
  .user [title] { color: var(--gold); }
  .quick.panel { width: 380px; }
  .keys { padding: 6px; }
  .short { width: 26px; font-size: 12px; color: var(--dim); }
  .calm { margin-left: auto; color: var(--dim); }
  .calm.quiet { color: var(--gold); }
  .menu.panel { width: 290px; }
  .menu h3 { padding: 8px 10px 4px; font-size: 11px; font-weight: 600; color: var(--dim); }
  .menu hr { height: 1px; margin: 5px 10px; border: none; background: var(--s3); }
  .menu img { width: 16px; height: 16px; }
  .panel.paper { width: max-content; min-width: 200px; max-width: 320px; padding: 6px; background: linear-gradient(var(--s2) 0 0), var(--sheet); }
  .panel.windows { width: max-content; max-width: min(964px, calc(100vw - 16px)); }
  .panel.clips { width: 560px; height: auto; max-height: min(520px, 50vh); display: flex; flex-direction: column; padding: 0; overflow: hidden; }
  .panel.start { width: 420px; height: 620px; display: flex; flex-direction: column; padding: 0; overflow: hidden; }
  .panel.start.center { width: 640px; height: auto; max-height: min(640px, 66vh); }
  .tray { width: 300px; padding: 6px; }
  .tray .window { align-items: center; gap: 6px; }
  .tray .x { height: 34px; }
  .x.on { color: var(--gold); background: none; }
  .notices.panel { width: 360px; }
  .notices p { color: var(--dim); margin: 4px 0 8px; }
  .all { color: var(--blue); padding: 4px 8px; }
  .notice { display: flex; margin: 0 -6px; border-radius: 8px; }
  .notice:hover { background: var(--s2); }
  .body { flex: 1; min-width: 0; display: grid; gap: 2px; padding: 8px; text-align: left; }
  .body small { display: flex; align-items: center; gap: 6px; color: var(--dim); }
  .body small img { width: 14px; height: 14px; }
  .body time { margin-left: auto; }
  .body b { font-weight: 600; }
  .body span { color: var(--dim); display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 4; line-clamp: 4; overflow: hidden; white-space: pre-line; overflow-wrap: anywhere; }
  header { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; margin-bottom: 8px; }
  h2 { font-size: 14px; font-weight: 600; }
  header span { color: var(--dim); overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .channel { display: grid; grid-template-columns: 32px 76px 1fr 28px; gap: 8px; align-items: center; height: 38px; }
  .channel button { height: 32px; display: grid; place-items: center; color: var(--blue); font-size: 15px; }
  .channel button:hover, .line:hover, .x:hover { background: var(--s2); }
  .channel.off { color: var(--dim); }
  .channel.off button { color: var(--dim); }
  .channel b { text-align: right; font-variant-numeric: tabular-nums; }
  .name { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  input { appearance: none; width: 100%; height: 22px; background: none; cursor: pointer; }
  input::-webkit-slider-runnable-track { height: 6px; border-radius: 3px; background: linear-gradient(90deg, var(--blue) var(--v), var(--s3) var(--v)); }
  input::-webkit-slider-thumb { appearance: none; width: 14px; height: 14px; margin-top: -4px; border-radius: 50%; background: var(--tx); }
  .line { width: 100%; height: 34px; padding: 0 10px; display: flex; align-items: center; gap: 10px; text-align: left; }
  .line i { width: 16px; text-align: center; color: var(--dim); }
  .line span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .line.on { color: var(--blue); }
  .line.away { color: var(--dim); }
  .window { display: flex; }
  .window .line { flex: 1; min-width: 0; }
  .x { width: 32px; color: var(--dim); }
</style>
