<!-- The desktop of each screen, small: the widgets are added and moved here. -->
<script lang="ts">
  import { forWidgets } from '../theme.svelte'
  import { tr } from '../tr'
  import { align, boxOf, free, move, partOf, resize, SIZES, STEP, twin, type Box, type Guide, type Kind, type Widget as Item } from '../widgets/widgets'
  import { full, paint, type Look } from '../widgets/look'
  import Widget from '../widgets/Widget.svelte'
  import City from './City.svelte'
  import { openMenu } from './context.svelte'
  import Looks from './Looks.svelte'
  import { place } from './place.svelte'
  import Reading from './Reading.svelte'
  import { api, attempt, note, type Step } from './store.svelte'

  interface Monitor { id: string; name: string; primary: boolean; place: { x: number; y: number }; w: number; h: number }
  const kinds: [Kind, string, string][] = [
    ['clock', tr('Clock'), 'fa-clock'],
    ['note', tr('Note'), 'fa-note-sticky'],
    ['sound', tr('Wave of the sound'), 'fa-music'],
    ['voice', tr('Wave of the microphone'), 'fa-microphone'],
    ['stats', tr('CPU, GPU and RAM'), 'fa-gauge-high'],
    ['agenda', tr('Appointments'), 'fa-calendar'],
    ['lyrics', tr('Lyrics'), 'fa-align-center'],
    ['weather', tr('Weather'), 'fa-cloud-sun'],
    ['media', tr('Music'), 'fa-compact-disc'],
  ]
  const nameOf = (kind: Kind) => kinds.find(([k]) => k === kind)![1]

  let widgets = $state<Item[]>([])
  let monitors = $state<Monitor[]>([])
  let at = $state('')
  let picked = $state<string | null>(null)
  let wide = $state(0)
  /** The wallpaper of each screen, or under '' the one on all of them. */
  let walls = $state<Record<string, string>>({})
  const screen = $derived(monitors.find((m) => m.id === at) ?? monitors.find((m) => m.primary) ?? monitors[0])
  const here = $derived(widgets.filter((w) => w.screen === screen?.id))
  const chosen = $derived(here.find((w) => w.id === picked))
  const scale = $derived(screen ? Math.min(wide / screen.w, 520 / screen.h) : 1)
  const file = $derived(screen && (walls[screen.id] ?? walls['']))
  const wall = $derived(file ? `url("/api/screens/preview?file=${encodeURIComponent(file)}")` : null)

  let saving = 0
  let held = $state.raw<{ id: string; x: number; y: number; size: boolean; from: Item; before: string } | null>(null)
  /** How the widgets were before the look being chosen now; empty if none is. */
  let trying = $state('')
  let why = $state('')
  async function read() {
    if (saving || held || trying) return
    const now = await api<{ widgets: Item[]; monitors: Monitor[] }>('widgets').catch((e: Error) => void (why = e.message))
    if (!now || saving || held || trying) return
    why = ''
    widgets = now.widgets
    monitors = now.monitors.sort((a, b) => a.place.x - b.place.x || a.place.y - b.place.y)
  }
  $effect(() => {
    read()
    api<{ shown: Record<string, string> }>('screens').then((now) => (walls = now.shown)).catch(() => {})
    // The notes are written on the desktop.
    const timer = setInterval(read, 2000)
    return () => clearInterval(timer)
  })
  async function put(all: string) {
    saving++
    widgets = JSON.parse(all)
    try {
      await api('widgets', 'PUT', widgets)
    } finally {
      saving--
    }
  }
  const step = (to: string, back: string): Step => async () => (await put(to), step(back, to))
  /** To call after a change; `before` is how they were. */
  function save(before: string) {
    const now = JSON.stringify(widgets)
    if (now === before) return
    note(step(before, now))
    attempt(put(now))
  }
  function change(work: () => void) {
    const before = JSON.stringify(widgets)
    work()
    save(before)
  }

  function add(kind: Kind) {
    const id = crypto.randomUUID()
    change(() => widgets.push({ id, kind, screen: screen!.id, ...partOf(free(SIZES[kind].start, here.map((w) => boxOf(w, screen!)), screen!), screen!), look: {}, text: '' }))
    picked = id
  }
  // The menu on the desktop brings here, to one of them.
  $effect(() => {
    const wanted = place.page === 'widgets' && place.part ? widgets.find((w) => w.id === place.part) : undefined
    if (!wanted) return
    ;[at, picked] = [wanted.screen, wanted.id]
    place.part = ''
    history.replaceState(null, '', '#widgets')
  })
  function copy(w: Item) {
    const id = crypto.randomUUID()
    change(() => widgets.push(twin($state.snapshot(w) as Item, id, widgets, screen!)))
    picked = id
  }
  function context(e: MouseEvent, w: Item) {
    picked = w.id
    openMenu(e, [
      { icon: 'fa-solid fa-clone', name: tr('Duplicate'), keys: 'Ctrl+D', run: () => copy(w) },
      { icon: 'fa-solid fa-paint-roller', name: tr('All the widgets like this'), run: () => everywhere(w) },
      ...monitors.filter((m) => m.id !== w.screen).map((m) => ({ icon: 'fa-solid fa-display', name: tr('Move to {0}', title(m)), run: () => send(w, m.id) })),
      null,
      { icon: 'fa-solid fa-trash', name: tr('Remove'), keys: tr('Del'), bad: true, run: () => remove(w.id) },
    ])
  }
  const remove = (id: string) => change(() => (widgets = widgets.filter((w) => w.id !== id)))
  function dress(w: Item, some: Partial<Look> | null, done: boolean) {
    trying ||= JSON.stringify(widgets)
    w.look = some ? { ...w.look, ...some } : {}
    if (done) settle()
  }
  function settle() {
    const before = trying
    trying = ''
    if (before) save(before)
  }
  const everywhere = (from: Item) => change(() => widgets.forEach((w) => w.id !== from.id && (w.look = { ...w.look, ...paint(full(from, forWidgets())) })))
  /** On another screen it keeps its size, not its part of the screen. */
  function send(w: Item, to: string) {
    const next = monitors.find((m) => m.id === to)!
    change(() => {
      const box = boxOf(w, screen!)
      const size = { w: Math.min(box.w, next.w), h: Math.min(box.h, next.h) }
      const taken = widgets.filter((o) => o.screen === to).map((o) => boxOf(o, next))
      Object.assign(w, { screen: to, ...partOf(free(size, taken, next), next) })
    })
    at = to
  }
  const shift = (from: Item, size: boolean, dx: number, dy: number) =>
    partOf(size ? resize(boxOf(from, screen!), dx, dy, screen!, SIZES[from.kind].least) : move(boxOf(from, screen!), dx, dy, screen!), screen!)

  /** What the widget being dragged is aligned with. */
  let guides = $state.raw<Guide[]>([])
  function down(e: PointerEvent, w: Item, size: boolean) {
    if (e.button) return
    e.stopPropagation()
    picked = w.id
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    held = { id: w.id, x: e.clientX, y: e.clientY, size, from: $state.snapshot(w), before: JSON.stringify(widgets) }
  }
  function drag(e: PointerEvent) {
    const w = held && widgets.find((w) => w.id === held!.id)
    if (!w || !held) return
    const [dx, dy] = [(e.clientX - held.x) / scale, (e.clientY - held.y) / scale]
    // Alt leaves it free.
    if (e.altKey || (!dx && !dy)) {
      guides = []
      Object.assign(w, shift(held.from, held.size, dx, dy))
      return
    }
    const others = here.filter((o) => o.id !== w.id).map((o) => boxOf(o, screen!))
    const found = align(boxOf(held.from, screen!), dx, dy, others, screen!, 8 / scale, held.size ? SIZES[w.kind].least : undefined)
    guides = found.guides
    Object.assign(w, partOf(found.box, screen!))
  }
  function drop() {
    const before = held?.before
    held = null
    guides = []
    if (before) save(before)
  }
  /** To a side or to the middle of the screen. */
  const putAt = (w: Item, axis: 'x' | 'y', part: number) =>
    change(() => {
      const box: Box = boxOf(w, screen!)
      const side = axis === 'x' ? 'w' : 'h'
      const room = screen![side] - box[side]
      box[axis] = part === 0.5 ? room / 2 : part ? Math.max(0, room - 20) : Math.min(20, room)
      Object.assign(w, partOf(box, screen!))
    })
  const places = [['x', 0, tr('Left'), 'fa-arrow-left'], ['x', 0.5, tr('In the middle, from left to right'), 'fa-arrows-left-right'], ['x', 1, tr('Right'), 'fa-arrow-right'], ['y', 0, tr('Top'), 'fa-arrow-up'], ['y', 0.5, tr('In the middle, from top to bottom'), 'fa-arrows-up-down'], ['y', 1, tr('Bottom'), 'fa-arrow-down']] as const
  function key(e: KeyboardEvent, w: Item) {
    const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]
    if (by) change(() => Object.assign(w, shift(w, e.shiftKey, by[0] * STEP, by[1] * STEP)))
    else if (e.key === 'Delete') remove(w.id)
    else if (e.ctrlKey && e.key === 'd') copy(w)
    else return
    e.preventDefault()
  }
  const title = (m: Monitor) => {
    const same = monitors.filter((o) => o.name === m.name)
    return same.length < 2 ? m.name : `${m.name}, ${same.indexOf(m) + 1}`
  }
</script>

<section>
  <header><h1>{tr('Widgets')}</h1></header>
  <p>{tr('They stay on the desktop, above the wallpaper and below the icons. Drag them where you want them; the corner changes their size. They align with the screen and with each other: hold Alt to place them freely. On the desktop, a right click on one opens its menu.')}</p>
  {#if screen}
  <div class="page"><div class="left">
    {#if monitors.length > 1}
      <div class="row" role="group" aria-label={tr('Screen')}>
        {#each monitors as m (m.id)}<button aria-pressed={m === screen} onclick={() => ((at = m.id), (picked = null))}><i class="fa-solid fa-display"></i> {title(m)}</button>{/each}
      </div>
    {/if}
    <div class="row add" role="group" aria-label={tr('Add a widget')}>
      {#each kinds as [kind, name, icon] (kind)}<button onclick={() => add(kind)}><i class="fa-solid fa-plus"></i><i class="fa-solid {icon}"></i>{name}</button>{/each}
    </div>
    <div class="room" bind:clientWidth={wide}>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="desk deck" style:background-image={wall} style:width="{screen.w * scale}px" style:height="{screen.h * scale}px" onpointerdown={() => (picked = null)}>
        <div class="real" style:width="{screen.w}px" style:height="{screen.h}px" style:transform="scale({scale})">
          {#each here as w (w.id)}
            {const box = $derived(boxOf(w, screen))}
            <div class={['item', { picked: picked === w.id }]} style:left="{box.x}px" style:top="{box.y}px" style:width="{box.w}px" style:height="{box.h}px" style:--line="{2 / scale}px" style:--grip="{16 / scale}px">
              <div class="look" inert><Widget widget={w} sample /></div>
              <button class="cover" aria-label={nameOf(w.kind)} aria-pressed={picked === w.id} oncontextmenu={(e) => context(e, w)} onpointerdown={(e) => down(e, w, false)} onpointermove={drag} onpointerup={drop} onpointercancel={drop} onfocus={() => (picked = w.id)} onkeydown={(e) => key(e, w)}></button>
              {#if picked === w.id}<span class="grip" onpointerdown={(e) => down(e, w, true)} onpointermove={drag} onpointerup={drop} onpointercancel={drop}></span>{/if}
            </div>
          {/each}
          {#each guides as g (g.axis)}<span class={['guide', g.axis]} style:left="{g.axis === 'x' ? g.at : g.from}px" style:top="{g.axis === 'x' ? g.from : g.at}px" style:--long="{g.to - g.from}px" style:--line="{1.5 / scale}px"></span>{/each}
        </div>
      </div>
    </div>
    {#if chosen}
      {const box = $derived(boxOf(chosen, screen))}
      {const near = $derived(Math.min(1, wide / box.w, 240 / box.h))}
      <!-- As big as it will be, if there's room. -->
      <div class="near deck" style:background-image={wall}>
        <div style:width="{box.w * near}px" style:height="{box.h * near}px"><div class="look" inert style:width="{box.w}px" style:height="{box.h}px" style:transform="scale({near})"><Widget widget={chosen} sample /></div></div>
      </div>
      {#if chosen.kind === 'voice'}<p>{tr('While it can be seen, Windows shows that the microphone is in use. Nothing is recorded.')}</p>{/if}
      {#if chosen.kind === 'note'}<p>{tr('Write in it directly on the desktop.')}</p>{/if}
      {#if chosen.kind === 'lyrics'}<p>{tr('Title and artist of what plays are sent to lrclib.net, which has the words. Nothing is sent if neither the widgets nor the bar show them.')}</p>{/if}
      {#if chosen.kind === 'agenda'}<p>{tr('It shows the calendars you chose in Connections.')}</p>{/if}
    {:else if !here.length}<p>{tr('This screen has no widgets. Without any, they use no memory at all.')}</p>{/if}
  </div>
  <aside class="fields" onfocusout={settle}>
    {#if chosen}
      <div class="row"><h2 class="grow">{nameOf(chosen.kind)}</h2><button title={tr('Duplicate')} aria-label={tr('Duplicate')} onclick={() => copy(chosen)}><i class="fa-solid fa-clone"></i></button><button class="bad" title={tr('Remove')} aria-label={tr('Remove')} onclick={() => remove(chosen.id)}><i class="fa-solid fa-trash"></i></button></div>
      {#if monitors.length > 1}
        <select aria-label={tr('Screen')} value={chosen.screen} onchange={(e) => send(chosen, e.currentTarget.value)}>
          {#each monitors as m (m.id)}<option value={m.id}>{title(m)}</option>{/each}
        </select>
      {/if}
      <div class="places" role="group" aria-label={tr('Place on the screen')}>
        {#each places as [axis, part, name, icon] (icon)}<button title={name} aria-label={name} onclick={() => putAt(chosen, axis, part)}><i class="fa-solid {icon}"></i></button>{/each}
      </div>
      {#if chosen.kind === 'weather'}<City />{/if}
      <Looks widget={chosen} onset={(some, done) => dress(chosen, some, done)} onall={() => everywhere(chosen)} />
    {:else}<p>{tr('Choose a widget to change its look: font, colors, background and more.')}</p>{/if}
  </aside></div>
  {:else}<Reading text={tr('Reading the screens…')} {why} again={read} />{/if}
</section>

<style>
  .add { flex-wrap: wrap; }
  .add button { display: flex; align-items: center; gap: 8px; }
  .add i:first-child { color: var(--gold); font-size: 11px; }
  .row [aria-pressed='true'] { outline: 2px solid var(--gold); outline-offset: -2px; }
  .room { width: 100%; }
  .desk { position: relative; margin: 0 auto; overflow: hidden; border-radius: var(--r); background: center / cover linear-gradient(120deg, #22344a, #3b2f4a 60%, #4a3a2c); }
  .real { position: absolute; inset: 0 auto auto 0; transform-origin: 0 0; }
  .item { position: absolute; }
  .look { width: 100%; height: 100%; }
  .cover { position: absolute; inset: 0; border-radius: 14px; cursor: move; touch-action: none; }
  .cover:hover { box-shadow: 0 0 0 var(--line) rgb(255 255 255 / 0.35); }
  .picked .cover { outline: none; box-shadow: 0 0 0 var(--line) var(--gold); }
  .grip { position: absolute; right: calc(var(--grip) / -2); bottom: calc(var(--grip) / -2); width: var(--grip); height: var(--grip); border-radius: 50%; background: var(--gold); cursor: nwse-resize; touch-action: none; }
  .page { width: 100%; display: grid; grid-template-columns: minmax(0, 1fr) 300px; gap: 18px; align-items: start; }
  .left { display: grid; gap: 14px; min-width: 0; }
  .places { display: grid; grid-template-columns: repeat(6, 1fr); gap: 6px; }
  .places button { padding: 0; }
  .guide { position: absolute; background: #ff4fa3; pointer-events: none; }
  .guide.x { width: var(--line); height: var(--long); margin-left: calc(var(--line) / -2); }
  .guide.y { height: var(--line); width: var(--long); margin-top: calc(var(--line) / -2); }
  .near { display: grid; place-items: center; padding: 24px 0; overflow: hidden; border-radius: var(--r); background: center / cover linear-gradient(120deg, #22344a, #3b2f4a 60%, #4a3a2c); }
  .near .look { transform-origin: 0 0; }
  aside { position: sticky; top: 0; max-height: calc(100vh - 56px); overflow-y: auto; background: var(--s1); border-radius: var(--r); padding: 16px; }
  @media (max-width: 900px) { .page { grid-template-columns: minmax(0, 1fr); } aside { position: static; max-height: none; } }
</style>
