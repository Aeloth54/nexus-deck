<script module lang="ts">
  export type Open = { what: 'start'; run?: boolean; bare?: boolean; about?: string; picture?: string } | { what: 'media' | 'tray' | 'stats' | 'volume' | 'notices' | 'clock' | 'ai' | 'net' | 'using' | 'weather' | 'battery' | 'light' | 'shot' | 'awake' | 'dictate' | 'scenes' | 'phone' | 'clips' | 'switch' | 'said' | 'blank' | 'pieces' | 'quick' | 'keys' } | { what: 'windows' | 'menu'; path: string; /** Opened by the mouse passing by. */ peek?: boolean }
  export interface On { show(e: Event, next: Open): void; menu(e: MouseEvent, next: Open): void; /** The menu of a piece, as Windows has it there. */ about(e: MouseEvent, id: string, app?: App): void; icon(e: MouseEvent, icon: TrayIcon, touch: Touch): void; shut(): void; /** Starts to dictate, or stops. */ dictate(e: Event, on: boolean): void; /** The mouse on an app, or away from it. */ hover(el: Element | null, app?: App): void }
</script>

<!-- What can be seen of the bar: on the edge of the screen, and in the Studio where it's arranged. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tr, locale } from '../tr'
  import { clock } from '../clock.svelte'
  import { media, mute, pc, wheel } from '../link.svelte'
  import type { Arranger } from './arrange.svelte'
  import { remains } from './awake'
  import { act, ai, apps, bar, deskName, icons, kept, tongues, link, orderPins, wantIcon, type App, type Touch, type Tongue, type TrayIcon } from './host.svelte'
  import Icon from '../Icon.svelte'
  import { modules, ZONES } from './modules'
  import TrayButton from './TrayButton.svelte'

  const nothing: On = { show() {}, menu() {}, about() {}, icon() {}, shut() {}, dictate() {}, hover() {} }
  let { on = nothing, box = $bindable(), startKey = $bindable(), opened, edit, sample = false, away = false, children }: {
    on?: On; box?: HTMLElement; startKey?: HTMLElement; opened?: string
    /** Its pieces can be dragged. */
    edit?: Arranger
    /** Inside the Studio. */
    sample?: boolean
    /** Out of the screen, until the mouse reaches its edge. */
    away?: boolean
    children?: Snippet
  } = $props()

  const upright = $derived(bar.edge === 'left' || bar.edge === 'right')
  const list = $derived(apps())
  $effect(() => list.forEach((a) => wantIcon(a.path)))
  const master = $derived(pc.volumes.master)
  /** Loud, low, mute. */
  const speaker = $derived(!master || master.muted ? 'fa-volume-xmark' : (master.level ?? 0) < 40 ? 'fa-volume-low' : 'fa-volume-high')
  const meters = $derived([['CPU', pc.stats.cpu], ['GPU', pc.stats.gpu], ['RAM', pc.stats.ram]] as const)
  const date = $derived(clock.day.toLocaleDateString(locale, upright ? { day: 'numeric', month: 'short' } : { weekday: 'short', day: 'numeric', month: 'short' }))
  /** The limit closest to the end. */
  const used = $derived(Math.max(-1, ...[ai.now?.claude, ai.now?.antigravity].flatMap((p) => p?.limits.map((l) => l.used) ?? [])))

  const always = $derived((bar.tray ?? []).filter(kept))
  /** A pinned app that is moving, and the order it would leave. */
  let held = $state<{ path: string; from: [number, number]; moving: boolean; order: string[]; /** The desktop under it, for its windows; one more than the last for a new one. */ desk: number | null } | null>(null)
  let dropped = false
  /** Its windows can be left on a desktop. */
  const sends = (app?: App) => !!app?.tasks.length && bar.sends && ZONES.some((z) => bar[z].includes('desks'))
  const moves = $derived(!!held?.moving && sends(list.find((a) => a.path === held!.path)))
  function grab(e: PointerEvent, app: App) {
    if (e.button || (!app.pin && !sends(app))) return
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    held = { path: app.path, from: [e.clientX, e.clientY], moving: false, order: bar.pins.map((p) => p.path), desk: null }
  }
  function drag(e: PointerEvent) {
    if (!held || !box) return
    const here = upright ? e.clientY : e.clientX
    if (!held.moving && Math.hypot(e.clientX - held.from[0], e.clientY - held.from[1]) < 6) return
    if (!held.moving) on.shut()
    held.moving = true
    const under = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('[data-desk]')
    held.desk = under && moves ? Number(under.dataset.desk) : null
    // Only pinned ones have a place of their own.
    if (held.desk !== null || !held.order.includes(held.path)) return
    const before = (el: HTMLElement) => { const r = el.getBoundingClientRect(); return (upright ? r.top + r.height / 2 : r.left + r.width / 2) < here }
    const others = [...box.querySelectorAll<HTMLElement>('[data-pin]')].filter((el) => el.dataset.pin !== held!.path)
    const order = held.order.filter((p) => p !== held!.path)
    order.splice(others.filter(before).length, 0, held.path)
    held.order = order
  }
  function drop(save: boolean) {
    if (held?.moving) {
      const { desk, path, order } = held
      const ids = list.find((a) => a.path === path)?.tasks.map((t) => t.id) ?? []
      if (save && desk !== null) desk !== bar.desks.now && act({ t: 'send', ids, at: desk < bar.desks.names.length ? desk : null })
      else if (save && order.includes(path)) orderPins(order)
      if (desk === null || desk === bar.desks.now) act({ t: 'back' })
      // The click that comes with letting go isn't a click on the app.
      dropped = true
      setTimeout(() => (dropped = false))
    }
    held = null
  }
  function touch(e: Event, app: App) {
    if (dropped) return
    if (!app.tasks.length) return act({ t: 'launch', path: app.path })
    if (app.tasks.length > 1) return on.show(e, { what: 'windows', path: app.path })
    on.shut()
    const [task] = app.tasks
    act({ t: 'toggle', id: task.id })
  }
  function middle(e: MouseEvent, app: App) {
    if (e.button !== 1) return
    e.preventDefault()
    act({ t: 'launch', path: app.path })
  }
  function play(c: 'toggle' | 'next' | 'previous') {
    media(c)
    act({ t: 'back' })
  }
  /** One desktop at a time, however fast the wheel turns. */
  let rolled = 0
  function roll(e: WheelEvent) {
    const at = bar.desks.now + Math.sign(e.deltaY)
    if (Date.now() - rolled < 250 || at < 0 || at >= bar.desks.names.length) return
    rolled = Date.now()
    act({ t: 'desk', at })
  }
  const sky = $derived(pc.weather[bar.city])
  /** The one that ends first. */
  const low = $derived(pc.batteries.reduce<(typeof pc.batteries)[number] | null>((a, b) => (a && a.level <= b.level ? a : b), null))
  /** Windows doesn't tell when the language of the keyboard changes: it goes with the window in use. */
  let spoken = $state.raw<Tongue[]>([])
  const speaks = $derived(ZONES.some((z) => bar[z].includes('keys')))
  $effect(() => {
    if (!speaks || sample) return
    const read = () => void tongues().then((all) => JSON.stringify(all) !== JSON.stringify(spoken) && (spoken = all), () => {})
    read()
    const timer = setInterval(read, 1500)
    return () => clearInterval(timer)
  })
  /** What an app draws on its icon: that of its first window that has something. */
  const markOf = (app: App) => app.tasks.map((t) => bar.marks[t.id]).find((m) => m)
  /** Something dragged stops on an app: its window comes to the front, to receive it. */
  let waits: ReturnType<typeof setTimeout> | undefined
  function over(app: App) {
    clearTimeout(waits)
    const task = app.tasks.find((t) => t.active) ?? app.tasks[0]
    if (task) waits = setTimeout(() => act({ t: 'show', id: task.id }), 450)
  }
  /** With the keyboard, from Win+T and Win+B. */
  function walk(e: KeyboardEvent) {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]
    if (!step || edit || !box || !document.activeElement?.closest('.zone')) return
    e.preventDefault()
    const all = [...box.querySelectorAll<HTMLElement>('.zone button')]
    all.at((all.indexOf(document.activeElement as HTMLElement) + step) % all.length)?.focus()
  }
  const awake = $derived(pc.power.awake !== null)
  const left = $derived(awake && remains(pc.power.awake!, clock.now))
  /** What is written goes to the window with the cursor: while the mouse is there Nexus takes the click
   * before the bar, which would take the keyboard from that window. */
  const quiet = (el: HTMLButtonElement) => {
    if (sample || edit) return
    const enter = () => {
      const r = el.getBoundingClientRect()
      Object.assign(window, { nexusPress: () => el.click() })
      act({ t: 'mine', place: [r.x, r.y, r.width, r.height] })
    }
    const leave = () => act({ t: 'mine', place: null })
    el.addEventListener('pointerenter', enter)
    el.addEventListener('pointerleave', leave)
    return () => (el.removeEventListener('pointerenter', enter), el.removeEventListener('pointerleave', leave), leave())
  }
  /** Pieces that now have nothing to show. */
  const blank = (id: string) => (id === 'start' && !bar.menu) || (id === 'tray' && !bar.tray?.length) || (id === 'media' && !pc.media) || (id === 'using' && !bar.using.length) || (id === 'apps' && !list.length) || (id === 'battery' && !low) || (id === 'keys' && spoken.length < 2)
</script>

{#snippet piece(id: string)}
  {#if id === 'start' && bar.menu}
    <button class="key first" bind:this={startKey} onclick={(e) => on.show(e, { what: 'start' })} oncontextmenu={(e) => on.about(e, 'start')} aria-label={tr('Start#menu')} aria-expanded={opened === 'start'}><i class="fa-solid fa-table-cells-large"></i></button>
  {:else if id === 'tray' && bar.tray?.length}
    <div class="icons">
      {#each always as icon (icon.id)}<TrayButton {icon} touched={on.icon} />{/each}
      <!-- With all of them on the bar too: from there they are taken off it. -->
      <button class="key" onclick={(e) => on.show(e, { what: 'tray' })} aria-label={tr('Other icons')} title={tr('Other icons')}><i class={['fa-solid', { top: 'fa-chevron-down', bottom: 'fa-chevron-up', left: 'fa-chevron-right', right: 'fa-chevron-left' }[bar.edge]]}></i></button>
    </div>
  {:else if id === 'desks'}
    <div class="desks" onwheel={roll}>
      {#each bar.desks.names as _, at (at)}
        <button class={['key', { now: at === bar.desks.now, over: moves && held?.desk === at }]} data-desk={at} aria-current={at === bar.desks.now} title={deskName(at)} aria-label={deskName(at)} onclick={() => (on.shut(), act(at === bar.desks.now ? { t: 'spread', back: true } : { t: 'desk', at }))} oncontextmenu={(e) => (e.preventDefault(), on.shut(), act({ t: 'spread', back: true }))}>{at + 1}</button>
      {/each}
      {#if moves}<button class={['key', { over: held?.desk === bar.desks.names.length }]} data-desk={bar.desks.names.length} aria-label={tr('New desktop')}><i class="fa-solid fa-plus"></i></button>{/if}
    </div>
  {:else if id === 'using' && bar.using.length}
    <button class="using" title={bar.using.map((u) => u.name).join(', ')} aria-label={tr('Microphone or camera in use')} onclick={(e) => on.show(e, { what: 'using' })}>
      {#if bar.using.some((u) => u.microphone)}<i class="fa-solid fa-microphone"></i>{/if}{#if bar.using.some((u) => u.camera)}<i class="fa-solid fa-video"></i>{/if}
    </button>
  {:else if id === 'notices'}
    <button class="bell" onclick={(e) => on.show(e, { what: 'notices' })} oncontextmenu={(e) => on.about(e, 'notices')} aria-label={tr('Notifications')}>
      <i class={['fa-solid fa-bell', { new: bar.notices?.length }]}></i>{#if bar.notices?.length}<b>{bar.notices.length}</b>{/if}
    </button>
  {:else if id === 'apps'}
    <div class="apps">
      {#each list as app (app.path)}
        <button
          class={['app', { run: app.tasks.length, on: app.tasks.some((t) => t.active), calls: app.tasks.some((t) => t.calls), held: held?.moving && held.path === app.path }]}
          data-pin={app.pin?.path} style:order={held?.moving ? (app.pin ? held.order.indexOf(app.path) : list.length) : undefined}
          onpointerdown={(e) => grab(e, app)} onpointermove={drag} onpointerup={() => drop(true)} onpointercancel={() => drop(false)}
          title={app.tasks.length ? undefined : app.name}
          onpointerenter={(e) => e.pointerType === 'mouse' && !e.buttons && app.tasks.length && on.hover(e.currentTarget, app)} onpointerleave={() => on.hover(null)}
          aria-label={app.name}
          onclick={(e) => touch(e, app)}
          onmousedown={(e) => middle(e, app)}
          oncontextmenu={(e) => (e.shiftKey && app.tasks.length ? on.about(e, 'apps', app) : on.menu(e, { what: 'menu', path: app.path }))}
          ondragenter={() => over(app)} ondragleave={() => clearTimeout(waits)} ondrop={() => clearTimeout(waits)}
        >
          {#if icons[app.path]}<img src={icons[app.path]} alt="" draggable="false" />{:else}<i class="fa-solid fa-window-maximize"></i>{/if}
          {#if app.tasks.length > 1}<small>{app.tasks.length}</small>{/if}
          {#if markOf(app)}
            {const mark = $derived(markOf(app)!)}
            {#if mark.state !== 'none'}<u class={['done', mark.state]}><i style:width={mark.state === 'busy' ? undefined : `${mark.done}%`}></i></u>{/if}
            {#if mark.image}<img class="badge" src={mark.image} alt="" draggable="false" />{/if}
          {/if}
        </button>
      {/each}
    </div>
  {:else if id === 'media' && pc.media}
    <div class="media">
      {#if !upright}<button class="key" onclick={() => play('previous')} aria-label={tr('Previous track')}><i class="fa-solid fa-backward-step"></i></button>{/if}
      <button class="key" onclick={() => play('toggle')} aria-label={pc.media.playing ? tr('Pause') : tr('Play')}><i class="fa-solid {pc.media.playing ? 'fa-pause' : 'fa-play'}"></i></button>
      <button class="key" onclick={() => play('next')} aria-label={tr('Next track')}><i class="fa-solid fa-forward-step"></i></button>
      {#if upright}
        <button class="key" onclick={(e) => on.show(e, { what: 'media' })} aria-label={pc.media.title}><i class="fa-solid fa-music"></i></button>
      {:else}
        <button class="track" onclick={(e) => on.show(e, { what: 'media' })}><b>{pc.media.title}</b> <span>{pc.media.artist}</span></button>
      {/if}
    </div>
  {:else if id === 'stats'}
    <button class="stats" onclick={(e) => on.show(e, { what: 'stats' })}>
      {#each meters as [name, value] (name)}
        <span><em>{name}</em><u><i style:width="{value ?? 0}%"></i></u></span>
      {/each}
    </button>
  {:else if id === 'ai'}
    <button class="volume ai" title={tr('AI limits')} onclick={(e) => on.show(e, { what: 'ai' })}>
      <i class="fa-solid fa-robot"></i><b class={{ full: used >= 90 }}>{used < 0 ? '–' : `${Math.round(used)}%`}</b>
    </button>
  {:else if id === 'net'}
    <button class="key" title={link.name || tr('No internet')} aria-label={tr('Network')} onclick={(e) => on.show(e, { what: 'net' })} oncontextmenu={(e) => on.about(e, 'net')}>
      <i class={['fa-solid', { wire: 'fa-network-wired', wifi: 'fa-wifi', none: 'fa-plug-circle-xmark' }[link.kind]]}></i>
    </button>
  {:else if id === 'volume'}
    <button class="volume" title={tr('Wheel: volume. Middle click: mute.')} onclick={(e) => on.show(e, { what: 'volume' })} oncontextmenu={(e) => on.about(e, 'volume')} onwheel={(e) => wheel(e, 'master')} onmousedown={(e) => e.button === 1 && (e.preventDefault(), mute('master'))}>
      <i class="fa-solid {speaker}"></i><b>{master?.level ?? '–'}</b>
    </button>
  {:else if id === 'weather'}
    <button class="volume" title={sky ? `${bar.city}: ${sky.text}` : tr('Weather')} onclick={(e) => on.show(e, { what: 'weather' })}>
      <i class={sky?.icon ?? 'fa-solid fa-cloud-sun'}></i><b>{sky ? `${sky.temperature}°` : bar.city ? '–' : tr('City?')}</b>
    </button>
  {:else if id === 'battery' && low}
    <button class="volume" title="{low.name}: {low.level}%" aria-label={tr('Batteries')} onclick={(e) => on.show(e, { what: 'battery' })}>
      <span class="thing"><Icon icon={low.icon} /></span><b class={{ full: low.level <= 20 && !low.charging }}>{low.level}%</b>
    </button>
  {:else if id === 'light'}
    {const all = $derived(pc.volumes['light:*']?.level)}
    <button class={['key', 'cup', { lit: pc.power.screens.some((s) => s.off) }]} title={all == null ? tr('Displays') : tr('Displays. Brightness: {0}%, the wheel changes it.', all)} aria-label={tr('Displays')} onclick={(e) => on.show(e, { what: 'light' })} onwheel={(e) => all != null && wheel(e, 'light:*')}><i class="fa-solid fa-display"></i></button>
  {:else if id === 'shot'}
    <button class="key" title={tr('Picture of the screen. Right click: video, text, colors and folder.')} aria-label={tr('Picture of the screen')} onclick={() => (on.shut(), act({ t: 'shot', film: false }))} oncontextmenu={(e) => on.menu(e, { what: 'shot' })}><i class="fa-solid fa-camera"></i></button>
  {:else if id === 'awake'}
    <button class={['key', 'cup', { lit: awake, wide: left }]} title={awake ? tr('The PC stays awake') : tr('Keep the PC awake')} aria-label={tr('Keep the PC awake')} aria-pressed={awake} onclick={(e) => on.show(e, { what: 'awake' })}><i class="fa-solid fa-mug-hot"></i>{#if left}<b>{left}</b>{/if}</button>
  {:else if id === 'scenes'}
    {const run = $derived(pc.scenes.run)}
    {const wrong = $derived(!run.busy && run.steps.some((s) => s.stage === 'missing' || s.stage === 'failed'))}
    <button class="volume scene" title={tr('Scenes')} aria-label={run.name ? tr('Scenes: {0}', run.name) : tr('Scenes')} onclick={(e) => on.show(e, { what: 'scenes' })}>
      <i class={['fa-solid', run.busy ? 'fa-spinner fa-spin' : wrong ? 'fa-triangle-exclamation' : 'fa-clapperboard']}></i>{#if run.name && !upright}<b>{run.name}</b>{/if}
    </button>
  {:else if id === 'phone'}
    <button class="key" title={tr('Send to the phone')} aria-label={tr('Phone')} onclick={(e) => on.show(e, { what: 'phone' })}><i class="fa-solid fa-mobile-screen"></i></button>
  {:else if id === 'dictate'}
    {const now = $derived(bar.voice.stage)}
    <button class={['key', 'voice', { opening: now === 'opening', hears: now === 'on' }]} {@attach quiet} title={now === 'off' ? tr('Dictate: the PC writes what you say where the cursor is') : tr('Listening: click to stop')} aria-label={tr('Dictate')} aria-pressed={now !== 'off'} onclick={(e) => on.dictate(e, now === 'off')} oncontextmenu={(e) => on.menu(e, { what: 'dictate' })}><i class="fa-solid fa-microphone-lines"></i></button>
  {:else if id === 'quick'}
    <button class="key" title={tr('Quick settings')} aria-label={tr('Quick settings')} onclick={(e) => on.show(e, { what: 'quick' })}><i class="fa-solid fa-toggle-on"></i></button>
  {:else if id === 'keys' && spoken.length > 1}
    {const now = $derived(spoken.find((t) => t.on))}
    <button class="key tongue" title={now?.name ?? tr('Keyboard language')} aria-label={tr('Keyboard language')} onclick={(e) => on.show(e, { what: 'keys' })}><b>{now?.short ?? '–'}</b></button>
  {:else if id === 'desktop'}
    <button class="key" title={tr('Show the desktop')} aria-label={tr('Show the desktop')} onclick={() => (on.shut(), act({ t: 'back' }), act({ t: 'windows', what: 'desktop' }))}><i class="fa-solid fa-window-minimize"></i></button>
  {:else if id === 'clock'}
    <button class="clock" onclick={(e) => on.show(e, { what: 'clock' })} oncontextmenu={(e) => on.about(e, 'clock')}><span>{date}</span><b>{clock.time}</b></button>
  {/if}
{/snippet}

<svelte:window onkeydown={walk} />
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div bind:this={box} class={['bar', bar.edge, bar.look, { upright, sample, away, moves: bar.hide && !sample, edit, arranging: edit && !sample }]} oncontextmenu={(e) => !edit && on.menu(e, { what: 'blank' })}>
  {#each ZONES as zone (zone)}
    <div class="zone" data-zone={zone}>
      {#each (edit?.layout ?? bar)[zone] as id (id)}
        {#if edit}
          <div class={['slot', { held: edit.held === id }]} data-id={id}>
            <div class="hold" role="button" tabindex="0" title={modules[id]?.[0]} aria-label={modules[id]?.[0]} onpointerdown={(e) => edit.down(e, id)} onkeydown={(e) => edit.keys(e, id)}>
              <div class="still" inert>
                {#if blank(id)}<span class="ghost"><i class="fa-solid {modules[id]?.[1]}"></i></span>{:else}{@render piece(id)}{/if}
              </div>
            </div>
            <button class="off" onclick={() => edit.remove(id)} aria-label={tr('Remove {0}', modules[id]?.[0] ?? id)} title={tr('Take off the bar')}><i class="fa-solid fa-xmark"></i></button>
          </div>
        {:else}{@render piece(id)}{/if}
      {/each}
    </div>
  {/each}
  {@render children?.()}
</div>

<style>
  .bar { --off: 0px; position: fixed; inset: var(--off) var(--off) auto; height: 40px; background: var(--sheet); padding: 0 6px; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, auto) minmax(min-content, 1fr); }
  .bottom { inset: auto var(--off) var(--off); }
  .upright { inset: var(--off) auto var(--off) var(--off); width: 56px; height: auto; padding: 6px 0; grid-template: minmax(0, 1fr) minmax(0, auto) minmax(min-content, 1fr) / 100%; }
  .right { inset: var(--off) var(--off) var(--off) auto; }
  .zone, .apps, .media { display: flex; align-items: center; min-width: 0; min-height: 0; gap: 2px; }
  .zone { gap: 6px; }
  .zone:nth-child(3) { justify-content: flex-end; }
  .upright :is(.zone, .apps, .media) { flex-direction: column; }
  .apps { overflow: auto; scrollbar-width: none; }
  .floating, .pieces { --off: 6px; }
  .floating, .pieces.arranging { border-radius: 12px; box-shadow: inset 0 0 0 1px var(--s3); overflow: hidden; }
  :global(html.tint) :is(.bar:not(.pieces), .pieces .zone) {
    background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 20%, transparent), transparent 42% 58%, color-mix(in srgb, var(--glow) 18%, transparent)), var(--sheet);
  }
  .moves { transition: transform 0.18s ease-out; }
  .away { transform: translateY(calc(-100% - 8px)); }
  .bottom.away { transform: translateY(calc(100% + 8px)); }
  .left.away { transform: translateX(calc(-100% - 8px)); }
  .right.away { transform: translateX(calc(100% + 8px)); }
  .pieces { gap: 8px; }
  .pieces:not(.arranging) { background: none; padding: 0; }
  .pieces .zone { justify-self: start; max-width: 100%; padding: 0 6px; border-radius: 12px; background: var(--sheet); box-shadow: inset 0 0 0 1px var(--s3); }
  .pieces .zone:nth-child(2) { justify-self: center; }
  .pieces .zone:nth-child(3) { justify-self: end; }
  .pieces .zone:not(:has(> *)) { visibility: hidden; }
  .upright.pieces .zone { align-self: start; justify-self: stretch; max-height: 100%; padding: 6px 0; }
  .upright.pieces .zone:nth-child(2) { align-self: center; }
  .upright.pieces .zone:nth-child(3) { align-self: end; }
  button { border-radius: 7px; }
  .bar button { flex: none; height: 32px; padding: 0 8px; display: flex; align-items: center; gap: 7px; }
  .bar button:hover { background: var(--s3); }
  .bar b { font-weight: 600; font-variant-numeric: tabular-nums; }
  .bar i { color: var(--dim); }
  .upright button { width: 44px; height: auto; min-height: 36px; padding: 5px 0; flex-direction: column; justify-content: center; gap: 3px; }
  .bar .app { position: relative; width: 40px; padding: 0; justify-content: center; }
  .app img { width: 22px; height: 22px; }
  .app::after { content: ''; position: absolute; left: 50%; bottom: 0; width: 0; height: 3px; border-radius: 2px; background: var(--dim); transform: translateX(-50%); transition: width 0.12s; }
  .run::after { width: 6px; }
  .on { background: var(--s2); }
  .on::after { width: 18px; background: var(--blue); }
  .calls::after { width: 18px; background: var(--gold); }
  .calls { animation: call 0.9s ease-in-out 5 alternate; }
  @keyframes call { to { background: var(--gold); } }
  .first[aria-expanded='true'] { background: var(--s2); }
  .bar .over { background: var(--gold); color: var(--ink); }
  .bar .over i { color: inherit; }
  .bar .held { background: var(--s3); outline: 2px solid var(--gold); outline-offset: -2px; cursor: grabbing; }
  .upright .app { height: 40px; }
  .upright .app::after { left: 0; top: 50%; bottom: auto; width: 3px; height: 0; transform: translateY(-50%); }
  .right .app::after { left: auto; right: 0; }
  .upright .run::after { height: 6px; }
  .upright :is(.on, .calls)::after { width: 3px; height: 18px; }
  .app small { position: absolute; right: 3px; top: 1px; font-size: 10px; color: var(--dim); }
  .app .badge { position: absolute; right: 2px; bottom: 5px; width: 15px; height: 15px; }
  .app:has(.done)::after { display: none; }
  .done { position: absolute; left: 6px; right: 6px; bottom: 1px; height: 4px; border-radius: 2px; background: var(--s3); overflow: hidden; }
  .bar .done i { display: block; height: 100%; background: var(--blue); }
  .bar .failed i { background: var(--bad); }
  .bar .paused i { background: var(--gold); }
  .bar .busy i { width: 40%; animation: wait 1.4s ease-in-out infinite alternate; }
  @keyframes wait { from { transform: translateX(-60%); } to { transform: translateX(210%); } }
  @media (prefers-reduced-motion: reduce) { .bar .busy i { width: 100%; animation: none; opacity: 0.6; } }
  :global(html.keys) .bar button:focus { outline: 2px solid var(--gold); outline-offset: -2px; }
  .tongue b { font-size: 12px; }
  .bar .key { width: 32px; padding: 0; justify-content: center; }
  .bar .wide { width: auto; padding: 0 8px; }
  .bar .lit i { color: var(--gold); }
  .upright .key { width: 44px; min-height: 30px; }
  .bar .first i { color: var(--blue); font-size: 16px; }
  .desks { display: flex; flex: none; gap: 1px; }
  .bar .desks .key { width: 26px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .bar .desks .now { background: var(--s3); color: var(--tx); font-weight: 600; }
  .bar .using i { color: var(--gold); }
  .bar .voice:is(.opening, .hears) i { color: var(--gold); }
  .bar .voice.opening { opacity: 0.6; }
  .bar .voice.hears { background: var(--s3); animation: speak 1.6s ease-in-out infinite; }
  @keyframes speak { 50% { box-shadow: inset 0 0 0 2px var(--gold); } }
  @media (prefers-reduced-motion: reduce) { .bar .voice.hears { animation: none; box-shadow: inset 0 0 0 2px var(--gold); } }
  .icons { display: flex; flex: none; align-items: center; }
  .upright :is(.icons, .desks) { flex-direction: column; }
  .bar.upright .desks .key { width: 44px; min-height: 26px; }
  .bar .new { color: var(--gold); }
  .bar .track { flex: 0 1 auto; min-width: 0; max-width: 340px; display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .track span, .clock span { color: var(--dim); }
  .stats span { display: flex; align-items: center; gap: 6px; margin-right: 5px; }
  .stats em { font-style: normal; font-size: 11px; color: var(--dim); }
  .stats u { width: 34px; height: 5px; border-radius: 3px; background: var(--s3); overflow: hidden; }
  .stats u i { display: block; height: 100%; background: var(--blue); }
  .upright .stats span { flex-direction: column; gap: 3px; margin: 0 0 3px; }
  .bar .volume i { width: 18px; color: var(--blue); }
  .thing { width: 18px; display: grid; place-items: center; color: var(--blue); }
  .volume b { min-width: 24px; text-align: right; }
  .upright .volume b { text-align: center; }
  .bar .full { color: var(--gold); }
  .ai b { min-width: 0; }
  .stats:hover u { background: var(--s1); }
  .clock span { text-transform: capitalize; }
  .upright .clock span { font-size: 11px; }
  /* All of it can be seen: where there is less room than on the screen, it scrolls. */
  .sample { position: absolute; min-width: max-content; grid-template-columns: repeat(3, max-content); justify-content: space-between; }
  .upright.sample { min-width: 0; min-height: max-content; grid-template: repeat(3, max-content) / 100%; align-content: space-between; }
  .arranging { grid-template-columns: minmax(0, 1fr) minmax(0, auto) minmax(min-content, 1fr) auto; }
  .upright.arranging { grid-template: minmax(0, 1fr) minmax(0, auto) minmax(min-content, 1fr) auto / 100%; }
  .edit { gap: 6px; }
  .edit .zone { outline: 1px dashed var(--dim); outline-offset: -3px; border-radius: 10px; min-width: 70px; }
  .pieces.edit .zone { visibility: visible; }
  .upright.edit .zone { min-width: 0; min-height: 60px; }
  .slot, .hold, .still { display: flex; align-items: center; min-width: 0; min-height: 0; }
  .slot { position: relative; border-radius: 7px; }
  .hold { cursor: grab; touch-action: none; border-radius: 7px; }
  .hold:hover { background: var(--s3); }
  .slot.held { outline: 2px solid var(--gold); outline-offset: -2px; background: var(--s3); }
  .slot.held .hold { cursor: grabbing; }
  .ghost { display: flex; align-items: center; gap: 7px; height: 32px; padding: 0 8px; color: var(--dim); white-space: nowrap; }
  .bar .off { position: absolute; z-index: 1; right: -4px; top: -3px; width: 18px; height: 18px; min-height: 0; padding: 0; justify-content: center; border-radius: 50%; background: var(--dim); font-size: 10px; opacity: 0; }
  .bar .off i { color: var(--bg); }
  .bar .off:hover { background: var(--bad); }
  .slot:hover .off, .off:focus-visible { opacity: 1; }
</style>
