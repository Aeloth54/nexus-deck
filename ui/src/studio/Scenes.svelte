<!-- Scenes: the PC as it was when they were saved, ready to come back with one click. -->
<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { locale, tr } from '../tr'
  import Icon from '../Icon.svelte'
  import { icons, wantIcon } from '../bar/host.svelte'
  import { pc, toast } from '../link.svelte'
  import HomePicker from './HomePicker.svelte'
  import { house, refresh } from './home.svelte'
  import IconPicker from './IconPicker.svelte'
  import { around, desk, read, title, type Monitor } from './monitors.svelte'
  import { openMenu } from './context.svelte'
  import { scenes } from './kept.svelte'
  import ProgramPicker, { type Program } from './ProgramPicker.svelte'
  import Reading from './Reading.svelte'
  import { desksOf, empty, isBrowser, kept, shifted, sized, spread, type Scene, type Spot } from './scenes'
  import { api, attempt, pageNames } from './store.svelte'

  read()
  scenes.read()
  let chosen = $state('')
  let picked = $state<number | null>(null)
  let painting = $state(false)
  let homes = $state(false)
  let busy = $state(false)
  let adding = $state(false)
  /** The desktop on the map. */
  let table = $state(0)
  /** The row whose values are open. */
  let values = $state('')

  const scene = $derived(scenes.now?.find((s) => s.id === chosen) ?? scenes.now?.[0])
  const spot = $derived(picked === null ? undefined : scene?.windows[picked])
  const monitors = $derived(desk.now?.monitors ?? [])
  const box = $derived(around(monitors.map((m) => m.place)))
  const groups = $derived(desk.now?.settings.sets ?? [])
  const uses = $derived(scene ? desksOf(scene) : 0)
  const tables = $derived(Math.max(uses, table + 1))
  const tableName = (at: number) => desk.now?.desks?.[at] || tr('Desktop {0}', `${at + 1}`)
  const shows = $derived(scene?.id)
  $effect(() => {
    void shows
    untrack(() => (table = scene?.desk ?? 0))
  })
  $effect(() => scene?.windows.forEach((w) => wantIcon(w.path)))
  $effect(() => void (scene?.home && refresh()))

  const save = scenes.save
  async function look() {
    busy = true
    // What was written a moment ago is still on its way.
    await scenes.settled()
    const now = await attempt(api<Scene>('scenes/now'))
    busy = false
    return now
  }
  function put(fresh: Scene) {
    scenes.now!.push(fresh)
    chosen = fresh.id
    picked = null
    save()
  }
  function free(name: string) {
    const names = scenes.now!.map((s) => s.name)
    if (!names.includes(name)) return name
    for (let n = 2; ; n++) if (!names.includes(`${name} ${n}`)) return `${name} ${n}`
  }
  async function add() {
    const now = await look()
    if (now) put({ ...empty(free(tr('New scene'))), windows: now.windows, desk: now.desk, audio: now.audio, lights: now.lights, walls: now.walls })
  }
  const copy = (s: Scene) => put({ ...($state.snapshot(s) as Scene), id: crypto.randomUUID(), name: free(tr('{0} copy', s.name)), at: null, days: [], boot: false })
  function context(e: MouseEvent, s: Scene) {
    chosen = s.id
    picked = null
    openMenu(e, [
      { icon: 'fa-solid fa-play', name: tr('Start#scene'), run: () => start(s.id) },
      null,
      { icon: 'fa-solid fa-pen', name: tr('Rename'), run: () => tick().then(() => document.querySelector<HTMLInputElement>('#sname')?.select()) },
      { icon: 'fa-solid fa-clone', name: tr('Duplicate'), run: () => copy(s) },
      null,
      { icon: 'fa-solid fa-trash', name: tr('Delete'), bad: true, run: drop },
    ])
  }
  /** What is switched off stays off, and each app keeps the sites chosen for it. */
  async function renew() {
    const now = await look()
    if (!now || !scene) return
    Object.assign(scene, kept($state.snapshot(scene) as Scene, now))
    picked = null
    save()
    toast(tr('The scene is now like the PC'))
  }
  async function toggle(key: 'audio' | 'lights' | 'walls' | 'page' | 'home', on: boolean) {
    const it = scene!
    if (key === 'home') {
      if (on) homes = true
      else it.home = null
    } else if (key === 'page') it.page = on ? (pageNames()[0] ?? null) : null
    else if (!on) it[key] = null
    else {
      const now = await look()
      if (!now) return
      if (key === 'walls') it.walls = now.walls ?? groups[0]?.id ?? null
      else (it[key] as unknown) = now[key]
      if (!it[key]) toast(key === 'walls' ? tr('Create a group of wallpapers in Screens first.') : tr('No monitor answers about its brightness.'))
    }
    save()
  }
  function drop() {
    scenes.now = scenes.now!.filter((s) => s.id !== scene!.id)
    picked = null
    save()
    toast(tr('Scene removed: Ctrl+Z brings it back'))
  }
  const start = async (id: string) => {
    await scenes.settled()
    attempt(api('scenes/start', 'POST', { id }))
  }

  function summary(s: Scene) {
    const n = s.windows.length
    const bright = Object.values(s.lights ?? {})
    const parts = [
      n && (n === 1 ? tr('1 window') : tr('{0} windows', n)),
      s.audio?.output?.[1].replace(/ \(.*\)$/, ''),
      bright.length && `${Math.max(...bright)}%`,
    ]
    return parts.filter(Boolean).join(', ') || tr('Nothing yet')
  }

  // --- The map
  const onScreen = (m: Monitor) => scene!.windows.map((w, at) => ({ w, at })).filter(({ w }) => !uses || (w.desk ?? 0) === table).filter(({ w }) => w.screen === m.id || (m.primary && !monitors.some((o) => o.id === w.screen)))
  const area = (w: Spot) => (w.state === 'full' ? [0, 0, 1, 1] : w.part)
  /** Those that can't be seen on the map: small, or behind another one. */
  const hidden = $derived.by(() => {
    if (!scene) return new Set<number>()
    const out = new Set<number>()
    for (const m of monitors) {
      const all = onScreen(m)
      for (const [n, { w, at }] of all.entries()) {
        const [x, y, wide, high] = area(w)
        const over = all.slice(0, n).some(({ w: o }) => {
          const [ox, oy, ow, oh] = area(o)
          return o.state !== 'away' && ox <= x + 0.03 && oy <= y + 0.03 && ox + ow >= x + wide - 0.03 && oy + oh >= y + high - 0.03
        })
        if (over || w.state === 'away') out.add(at)
      }
    }
    return out
  })
  const near = (n: number) => Math.min(1, Math.max(0, n))
  function place(w: Spot) {
    const [x, y, wide, high] = area(w)
    const [l, t] = [near(x), near(y)]
    return `left:${l * 100}%;top:${t * 100}%;width:${(near(x + wide) - l) * 100}%;height:${(near(y + high) - t) * 100}%`
  }
  const tints = ['#7c8cf8', '#5cc8f0', '#e6bd6a', '#5fce86', '#c38df0', '#f08a7c', '#7fd6c2', '#f0a35c']
  const tint = (w: Spot) => tints[[...(w.exe || w.path)].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7) % tints.length]

  // --- Moving them
  let held: { at: number; x: number; y: number; w: number; h: number; size: boolean; part: Spot['part']; moved: boolean; first: Pick<Spot, 'part' | 'state' | 'screen'> } | null = null
  /** The desktop under the window that moves. */
  let over = $state<number | null>(null)
  let dropped = false
  let map = $state<HTMLElement>()
  function grab(e: PointerEvent, at: number, size = false) {
    if (e.button) return
    e.stopPropagation()
    const w = scene!.windows[at]
    const screen = (e.currentTarget as Element).closest('.glass')!.getBoundingClientRect()
    held = { at, x: e.clientX, y: e.clientY, w: screen.width, h: screen.height, size, part: [...area(w)] as Spot['part'], moved: false, first: { part: [...w.part], state: w.state, screen: w.screen } }
  }
  function drag(e: PointerEvent) {
    if (!held) return
    const [dx, dy] = [e.clientX - held.x, e.clientY - held.y]
    if (!held.moved && Math.hypot(dx, dy) < 5) return
    const w = scene!.windows[held.at]
    held.moved = true
    picked = held.at
    const tab = held.size ? undefined : document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('[data-table]')
    over = tab ? Number(tab.dataset.table) : null
    if (over !== null) return void Object.assign(w, held.first)
    // One as big as the screen gets smaller, or there would be nowhere to move it.
    if (w.state === 'full' && !held.size) held.part = [near((held.x - glass(w).left) / held.w - 0.3), 0, 0.6, 0.6]
    w.state = 'normal'
    const to = held.size ? null : under(e)
    if (to && to.id !== w.screen) {
      const r = to.box
      w.screen = to.id
      Object.assign(held, { x: e.clientX, y: e.clientY, w: r.width, h: r.height, part: shifted([(e.clientX - r.left) / r.width - w.part[2] / 2, (e.clientY - r.top) / r.height - 0.05, w.part[2], w.part[3]], 0, 0) })
      w.part = held.part
      return
    }
    w.part = (held.size ? sized : shifted)(held.part, dx / held.w, dy / held.h, e.altKey)
  }
  const glasses = () => [...(map?.querySelectorAll<HTMLElement>('.glass') ?? [])]
  const glass = (w: Spot) => (glasses().find((g) => g.dataset.id === w.screen) ?? glasses()[0]).getBoundingClientRect()
  function under(e: PointerEvent) {
    for (const g of glasses()) {
      const box = g.getBoundingClientRect()
      if (e.clientX >= box.left && e.clientX < box.right && e.clientY >= box.top && e.clientY < box.bottom) return { id: g.dataset.id!, box }
    }
  }
  function letGo() {
    if (held?.moved) {
      if (over !== null) move(held.at, over)
      over = null
      save()
      // The click of letting go doesn't choose anything.
      dropped = true
      setTimeout(() => (dropped = false))
    }
    held = null
  }
  /** To another desktop, that comes on the map with it. */
  function move(at: number, to: number) {
    scene!.windows[at].desk = to
    table = to
  }
  function arrows(e: KeyboardEvent, at: number) {
    const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]
    const w = scene!.windows[at]
    if (e.key === 'Delete') take(at)
    else if (by && w.state === 'normal') {
      w.part = (e.shiftKey ? sized : shifted)(w.part, by[0] / 20, by[1] / 20, true)
      save()
    } else return
    e.preventDefault()
  }
  function windowMenu(e: MouseEvent, at: number) {
    picked = null
    choose(at)
    const w = scene!.windows[at]
    openMenu(e, [
      ...shapes.filter(([s]) => s !== w.state).map(([state, name, icon]) => ({ icon, name, run: () => { w.state = state; save() } })),
      null,
      { icon: 'fa-solid fa-xmark', name: tr('Take it out of the scene'), keys: tr('Del'), bad: true, run: () => take(at) },
    ])
  }
  const shapes = [['normal', tr('In its place'), 'fa-regular fa-window-restore'], ['full', tr('As big as the screen'), 'fa-regular fa-window-maximize'], ['away', tr('Minimized'), 'fa-regular fa-window-minimize']] as const
  function take(at: number) {
    picked = null
    scene!.windows.splice(at, 1)
    save()
  }
  function bring(p: Program) {
    const screen = (monitors.find((m) => m.primary) ?? monitors[0])?.id ?? ''
    // Each one a little further, or it would hide the one before.
    const step = (scene!.windows.length % 5) * 0.06
    scene!.windows.unshift({ path: p.path, exe: p.exe, name: p.name, title: '', screen, part: [0.1 + step, 0.1 + step, 0.55, 0.6], state: 'normal', open: [], fresh: false, desk: uses ? table : null })
    picked = null
    choose(0)
    save()
  }

  // --- When it starts by itself
  const week = Array.from({ length: 7 }, (_, d) => new Date(2024, 0, 1 + d).toLocaleDateString(locale, { weekday: 'short' }))
  function day(d: number) {
    const it = scene!
    const now = it.days.length ? it.days : [0, 1, 2, 3, 4, 5, 6]
    const next = now.includes(d) ? now.filter((n) => n !== d) : [...now, d].sort()
    // All of them is the same as none; and at least one stays.
    if (next.length) it.days = next.length === 7 ? [] : next
    save()
  }
  function boot(on: boolean) {
    for (const s of scenes.now!) s.boot = on && s.id === scene!.id
    save()
  }

  // --- The chosen window
  let sites = $state(false)
  function choose(at: number) {
    picked = picked === at ? null : at
    sites = !!scene!.windows[at].open.length
  }
  function site(at: number, text: string) {
    if (text.trim()) spot!.open[at] = text.trim()
    else spot!.open.splice(at, 1)
    save()
  }
  async function folder() {
    const it = spot!
    const path = (await attempt(api<{ path: string | null }>('choose/folder', 'POST')))?.path
    if (path) {
      it.open = [path]
      save()
    }
  }
  const nameOf = (id: string) => (id === 'master' ? tr('Volume') : (pc.faders?.choices.find((c) => c.id === id)?.name ?? id.replace(/^app:/, '').replace(/\.exe$/, '')))
  const sound = $derived.by(() => {
    if (!scene?.audio) return tr('It stays as it is')
    const { output, levels } = scene.audio
    const all = Object.entries(levels).filter(([id]) => !id.startsWith('app:')).sort(([a], [b]) => +(b === 'master') - +(a === 'master'))
    const said = all.map(([id, v]) => `${nameOf(id)} ${v}%`).join(', ')
    return [output && tr('Plays on: {0}.', output[1]), said].filter(Boolean).join(' ')
  })
  const screenOf = (id: string) => { const m = monitors.find((o) => o.id === id); return m ? title(m) : tr('Disconnected screen') }
  const lights = $derived.by(() => {
    const all = Object.entries(scene?.lights ?? {})
    if (!scene?.lights) return tr('The brightness stays as it is')
    if (all.length && new Set(all.map(([, v]) => v)).size === 1) return tr('Brightness {0}%', all[0][1])
    return all.map(([id, v]) => `${screenOf(id)} ${v}%`).join(', ')
  })
</script>

{#snippet picture(w: Spot)}
  {#if icons[w.path]}<img src={icons[w.path]} alt="" draggable="false" />{:else}<i class="fa-solid fa-window-maximize"></i>{/if}
{/snippet}

<section class="scenes">
  <header>
    <h1>{tr('Scenes')}</h1>
    <span class="new"><button disabled={!scenes.now} onclick={() => put(empty(free(tr('New scene'))))}><i class="fa-solid fa-plus"></i> {tr('New, empty')}</button>
    <button class="main" disabled={busy || !scenes.now} onclick={add}><i class="fa-solid fa-camera"></i> {tr('New: save how it is now')}</button></span>
  </header>
  {#if !scenes.now}<Reading text={tr('Reading the scenes…')} why={scenes.why} again={scenes.read} />
  {:else if !scenes.now.length}
    <p>{tr('Put windows, volume and brightness the way you like them for something, such as work or a movie, then save. One click brings everything back: open apps go to their place, the others are opened.')}</p>
  {:else if scene}
    <div class="cards">
      {#each scenes.now as s (s.id)}
        <button class={['card', { now: s === scene }]} aria-pressed={s === scene} onclick={() => { chosen = s.id; picked = null }} oncontextmenu={(e) => context(e, s)}>
          <span class="face"><Icon icon={s.icon || 'fa-solid fa-clapperboard'} /></span>
          <span><b>{s.name || tr('Without a name')}</b><small>{summary(s)}</small></span>
        </button>
      {/each}
    </div>

    <article class="map">
      <div class="row">
        <button class="face" onclick={() => (painting = true)} aria-label={tr('Change the icon')} title={tr('Change the icon')}><Icon icon={scene.icon || 'fa-solid fa-clapperboard'} /></button>
        <input id="sname" bind:value={scene.name} onchange={save} maxlength="60" aria-label={tr('Name of the scene')} placeholder={tr('Name of the scene')} spellcheck="false" />
        <span class="grow"></span>
        <button class="quiet" onclick={() => copy(scene)} aria-label={tr('Duplicate')} title={tr('Duplicate')}><i class="fa-solid fa-clone"></i></button>
        <button class="quiet" onclick={drop} aria-label={tr('Remove the scene')} title={tr('Remove the scene')}><i class="fa-solid fa-trash"></i></button>
        <button onclick={() => (adding = true)}><i class="fa-solid fa-plus"></i> {tr('Add an app')}</button>
        <button disabled={busy} onclick={renew}><i class="fa-solid fa-camera"></i> {tr('Update to how it is now')}</button>
        <button class="main" onclick={() => start(scene.id)}><i class="fa-solid fa-play"></i> {tr('Start#scene')}</button>
      </div>
      {#if uses}
        <div class="tables" role="group" aria-label={tr('Desktops#virtual')}>
          {#each { length: tables } as _, at (at)}
            <button class={{ over: over === at }} aria-pressed={table === at} data-table={at} onclick={() => { table = at; picked = null }}>{tableName(at)}{#if scene.windows.some((w) => (w.desk ?? 0) === at)}<b>{scene.windows.filter((w) => (w.desk ?? 0) === at).length}</b>{/if}</button>
          {/each}
          {#if tables < 10}<button class={{ over: over === tables }} data-table={tables} onclick={() => { table = tables; picked = null }} aria-label={tr('New desktop')} title={tr('New desktop')}><i class="fa-solid fa-plus"></i></button>{/if}
        </div>
      {/if}
      {#if monitors.length}
        <div class="desk" bind:this={map} style:aspect-ratio="{box.w} / {box.h}" style:width="min(100%, 900px, {Math.round((250 * box.w) / box.h)}px)">
          {#each monitors as m (m.id)}
            <div class="screen" style="left:{((m.place.x - box.x) / box.w) * 100}%;top:{((m.place.y - box.y) / box.h) * 100}%;width:{(m.place.w / box.w) * 100}%;height:{(m.place.h / box.h) * 100}%">
              <div class="glass" data-id={m.id}>
                {#each onScreen(m).filter(({ at }) => !hidden.has(at)).reverse() as { w, at } (at)}
                  <button class={['window', { now: picked === at }]} style="{place(w)};--tint:{tint(w)}" aria-pressed={picked === at} title={w.title || w.name} onclick={() => dropped || choose(at)} oncontextmenu={(e) => windowMenu(e, at)}
                    onpointerdown={(e) => grab(e, at)} onkeydown={(e) => arrows(e, at)}>
                    {@render picture(w)}<span>{w.name}</span>
                    {#if picked === at && w.state === 'normal'}<i class="grip" role="presentation" onpointerdown={(e) => grab(e, at, true)}></i>{/if}
                  </button>
                {/each}
              </div>
              <small>{title(m)}</small>
            </div>
          {/each}
        </div>
      {/if}
      {#if hidden.size}
        <div class="others">
          <small>{tr('Behind the others or minimized')}</small>
          {#each scene.windows as w, at (at)}
            {#if hidden.has(at)}<button class={{ now: picked === at }} aria-pressed={picked === at} title={w.title} onclick={() => choose(at)} oncontextmenu={(e) => windowMenu(e, at)}>{@render picture(w)}<span>{w.name}</span></button>{/if}
          {/each}
        </div>
      {/if}
      <p>{scene.windows.length ? uses ? tr('Drag the windows where you want them, also on the name of another desktop. The desktops that are missing are created.') : tr('Drag the windows where you want them, or click one to choose what it opens.') : tr('This scene moves no windows. Add an app to give it a place.')}</p>
    </article>

    <div class="under">
      <article class="rows">
        {#snippet row(icon: string, name: string, text: string, on: boolean, change: (on: boolean) => void)}
          <label><i class="fa-solid {icon}"></i><span><b>{name}</b><small>{text}</small></span><input type="checkbox" class="sw" role="switch" checked={on} disabled={busy} onchange={(e) => { const it = e.currentTarget; change(it.checked); queueMicrotask(() => (it.checked = on)) }} /></label>
        {/snippet}
        {#snippet more(which: string)}
          <div class="part"><button class="quiet" aria-expanded={values === which} onclick={() => (values = values === which ? '' : which)}>{values === which ? tr('Hide the values') : tr('Change the values')}</button></div>
        {/snippet}
        {#snippet level(all: Record<string, number>, id: string, name: string)}
          <div class="part value"><span title={name}>{name}</span><input type="range" min="0" max="100" value={all[id]} aria-label={name} oninput={(e) => (all[id] = +e.currentTarget.value)} onchange={save} /><b>{all[id]}%</b><button class="quiet" onclick={() => { delete all[id]; save() }} aria-label={tr('Leave {0} as it is', name)} title={tr('Leave {0} as it is', name)}><i class="fa-solid fa-xmark"></i></button></div>
        {/snippet}
        {@render row('fa-volume-high', 'Audio', sound, !!scene.audio, (on) => toggle('audio', on))}
        {#if scene.audio}
          {@render more('audio')}
          {#if values === 'audio'}{#each Object.keys(scene.audio.levels).sort((a, b) => +(b === 'master') - +(a === 'master') || +a.startsWith('app:') - +b.startsWith('app:')) as id (id)}{@render level(scene.audio.levels, id, nameOf(id))}{/each}{/if}
        {/if}
        {@render row('fa-sun', tr('Screens'), lights, !!scene.lights, (on) => toggle('lights', on))}
        {#if scene.lights}
          {@render more('lights')}
          {#if values === 'lights'}{#each Object.keys(scene.lights) as id (id)}{@render level(scene.lights, id, screenOf(id))}{/each}{/if}
        {/if}
        {@render row('fa-image', tr('Wallpapers'), scene.walls ? tr('Group {0}', groups.find((g) => g.id === scene.walls)?.name ?? tr('that no longer exists')) : tr('They stay as they are'), !!scene.walls, (on) => toggle('walls', on))}
        {#if scene.walls && groups.length > 1}
          <div class="part"><select bind:value={scene.walls} onchange={save} aria-label={tr('Wallpapers')}>{#each groups as g (g.id)}<option value={g.id}>{g.name}</option>{/each}</select></div>
        {/if}
        {@render row('fa-mobile-screen', tr('Page of the deck'), scene.page ?? tr('It stays on its page'), !!scene.page, (on) => toggle('page', on))}
        {#if scene.page}
          <div class="part"><select bind:value={scene.page} onchange={save} aria-label={tr('Page of the deck')}>{#each new Set([...pageNames(), scene.page]) as p (p)}<option value={p}>{p}</option>{/each}</select></div>
        {/if}
        {@render row('fa-house', tr('Home'), scene.home ? (house.list.find((e) => e.id === scene.home)?.name ?? scene.home) : tr('A scene or a script of Home Assistant'), !!scene.home, (on) => toggle('home', on))}
        {@render row('fa-window-minimize', tr('Hide the other windows'), tr('Those that aren’t in the scene are minimized, not closed'), scene.alone, (on) => { scene.alone = on; save() })}
        {@render row('fa-clone', tr('Desktops#virtual'), uses ? tr('Each window has its own desktop') : tr('The windows go to the desktop you are on'), uses > 0, (on) => { spread(scene, on); table = scene.desk ?? 0; save() })}
        {#if uses}
          <div class="part"><select value={scene.desk ?? ''} onchange={(e) => { const at = e.currentTarget.value; scene.desk = at === '' ? null : +at; save() }} aria-label={tr('Where it ends')}>
            {#each { length: tables } as _, at (at)}<option value={at}>{tr('It ends on {0}', tableName(at))}</option>{/each}
            <option value="">{tr('It leaves you on the desktop you are on')}</option>
          </select></div>
        {/if}
        {@render row('fa-clock', tr('At a time'), scene.at ? tr('It starts by itself, if the PC is on') : tr('It starts only when you ask'), !!scene.at, (on) => { scene.at = on ? '20:00' : null; save() })}
        {#if scene.at}
          <div class="part days">
            <input type="time" required value={scene.at} aria-label={tr('Time')} onchange={(e) => { if (e.currentTarget.value) { scene.at = e.currentTarget.value; save() } }} />
            {#each week as name, d (d)}<button aria-pressed={!scene.days.length || scene.days.includes(d)} onclick={() => day(d)}>{name}</button>{/each}
          </div>
        {/if}
        {@render row('fa-power-off', tr('When the PC is turned on'), tr('Right after you sign in to Windows. Only one scene does it'), scene.boot, boot)}
      </article>

      {#if spot}
        <article class="fields">
          <h2>{@render picture(spot)} {spot.name}</h2>
          {#if spot.title}<small>{spot.title}</small>{/if}
          {#if isBrowser(spot.exe)}
            <span>{tr('What it opens')}</span>
            <div class="tabs">
              <button aria-pressed={sites} onclick={() => (sites = true)}>{tr('These sites')}</button>
              <button aria-pressed={!sites} onclick={() => { sites = false; spot.open = []; save() }}>{tr('As the browser wants')}</button>
            </div>
            {#if sites}
              {#each spot.open as address, at (at)}
                <input value={address} onchange={(e) => site(at, e.currentTarget.value)} aria-label={tr('Site')} spellcheck="false" />
              {/each}
              {#key spot.open.length}<input placeholder={tr('Add a site')} onchange={(e) => site(spot.open.length, e.currentTarget.value)} aria-label={tr('Add a site')} spellcheck="false" />{/key}
            {/if}
          {:else if spot.exe === 'explorer.exe'}
            <span>{tr('What it opens')}</span>
            <button onclick={folder}>{spot.open[0] ?? tr('Choose a folder…')}</button>
          {/if}
          <span>{tr('How it is')}</span>
          <select value={spot.state} onchange={(e) => { spot.state = e.currentTarget.value as Spot['state']; save() }} aria-label={tr('How it is')}>{#each shapes as [state, name] (state)}<option value={state}>{name}</option>{/each}</select>
          {#if uses}
            <span>{tr('Its desktop')}</span>
            <select value={spot.desk ?? 0} onchange={(e) => { move(picked!, +e.currentTarget.value); save() }} aria-label={tr('Its desktop')}>{#each { length: Math.min(10, tables + 1) } as _, at (at)}<option value={at}>{tableName(at)}</option>{/each}</select>
          {/if}
          <span>{tr('If it’s already open')}</span>
          <div class="tabs">
            <button aria-pressed={!spot.fresh} onclick={() => { spot.fresh = false; save() }}>{tr('Moves it')}</button>
            <button aria-pressed={spot.fresh} onclick={() => { spot.fresh = true; save() }}>{tr('Opens another one')}</button>
          </div>
          {#if sites && spot.open.length && !spot.fresh}<small>{tr('The sites are opened only when the browser is closed.')}</small>{/if}
          <button class="quiet bad" onclick={() => take(picked!)}>{tr('Take it out of the scene')}</button>
        </article>
      {/if}
    </div>
  {/if}
</section>

{#if painting && scene}<IconPicker value={scene.icon} onpick={(icon) => { scene.icon = icon; save() }} onclose={() => (painting = false)} />{/if}
{#if adding && scene}<ProgramPicker onpick={bring} onclose={() => (adding = false)} />{/if}
{#if homes && scene}<HomePicker only={/^(scene|script)\./} onpick={(e) => { scene.home = e.id; save() }} onclose={() => (homes = false)} />{/if}

<!-- Not on the window itself: going to another screen it's drawn again. -->
<svelte:window onfocus={scenes.read} onpointermove={drag} onpointerup={letGo} onpointercancel={letGo} />

<style>
  .new { display: flex; gap: 8px; }
  .grip { position: absolute; right: 0; bottom: 0; width: 14px; height: 14px; cursor: nwse-resize; touch-action: none; background: linear-gradient(135deg, transparent 50%, var(--gold) 50%); }
  .window { touch-action: none; }
  .rows .value { display: grid; grid-template-columns: 150px minmax(0, 1fr) 44px 34px; align-items: center; gap: 12px; }
  .value span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; }
  .value b { text-align: right; font-size: 13px; font-variant-numeric: tabular-nums; }
  .days { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .days input { width: 110px; margin-right: 8px; }
  .days button { height: 32px; padding: 0 10px; font-size: 13px; }
  .cards, .under { width: 100%; max-width: var(--wide); }
  .under article { background: var(--s1); border-radius: var(--r); }
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 10px; }
  button.card { height: auto; min-height: 66px; padding: 12px 18px; display: flex; align-items: center; gap: 16px; text-align: left; background: var(--s1); border-radius: var(--r); }
  .card.now { box-shadow: 0 0 0 2px var(--gold); }
  .card span:last-child { min-width: 0; display: grid; gap: 3px; }
  .card :is(b, small) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .card small { color: var(--dim); font-size: 13px; }
  .face { color: var(--gold); font-size: 20px; display: grid; place-items: center; min-width: 26px; }
  .map { padding: 16px; display: grid; gap: 14px; justify-items: center; }
  .map > .row { width: 100%; flex-wrap: wrap; }
  .map .row input { width: 220px; }
  .map button.face { width: 40px; padding: 0; font-size: 17px; }
  .map p { font-size: 13px; }
  .desk { position: relative; margin-bottom: 20px; }
  .tables { display: flex; flex-wrap: wrap; justify-content: center; gap: 4px; }
  .tables button { display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 13px; font-size: 13px; }
  .tables [aria-pressed='true'] { background: var(--s3); font-weight: 600; }
  .tables b { min-width: 18px; color: var(--dim); font-weight: 500; }
  .tables .over { box-shadow: 0 0 0 2px var(--gold); }
  .screen { position: absolute; padding: 0 3px; }
  .screen > .glass { position: relative; width: 100%; height: 100%; overflow: hidden; border-radius: 7px; background: var(--s2); border: 4px solid var(--s3); }
  .screen > small { display: block; margin-top: 4px; text-align: center; font-size: 12px; color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  button.window { position: absolute; height: auto; padding: 4px; display: grid; place-content: center; justify-items: center; gap: 5px; overflow: hidden; border-radius: 5px; font-size: 12px; background: color-mix(in srgb, var(--tint) 28%, var(--s1)); border: 1px solid var(--s2); border-top: 3px solid var(--tint); }
  button.window:hover { background: color-mix(in srgb, var(--tint) 42%, var(--s1)); }
  .window.now { outline: 2px solid var(--gold); outline-offset: -2px; }
  .window span { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  img { width: 22px; height: 22px; object-fit: contain; }
  .window i { font-size: 18px; color: var(--tint); }
  .others { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 6px; }
  .others small { color: var(--dim); }
  .others button { display: flex; align-items: center; gap: 7px; height: 30px; padding: 0 10px; font-size: 13px; }
  .others img { width: 16px; height: 16px; }
  .others .now { box-shadow: 0 0 0 2px var(--gold); }
  .under { display: flex; align-items: flex-start; gap: 12px; }
  .rows { flex: 1; min-width: 0; }
  .rows label > i { width: 20px; text-align: center; color: var(--blue); }
  .rows label { gap: 16px !important; }
  .rows .part { padding: 0 18px 13px 54px !important; border: 0 !important; }
  .rows .part select { width: 100%; }
  article.fields { width: 320px; flex: none; padding: 16px; }
  .fields h2 { display: flex; align-items: center; gap: 10px; font-size: 16px; }
  .fields > small { color: var(--dim); overflow-wrap: anywhere; line-height: 1.4; }
  .fields > span { margin-top: 6px; color: var(--dim); font-size: 12px; }
  .tabs { display: grid; grid-template-columns: 1fr 1fr; gap: 3px; padding: 3px; border-radius: 8px; background: var(--s2); }
  .tabs button { height: 30px; padding: 0 6px; background: none; font-size: 13px; }
  .tabs [aria-pressed='true'] { background: var(--s3); font-weight: 600; }
  @media (max-width: 1000px) { .under { flex-direction: column; } .rows, article.fields { width: 100%; } }
</style>
