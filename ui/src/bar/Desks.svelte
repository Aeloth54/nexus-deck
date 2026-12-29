<!-- The desktops of Windows with their windows, small and alive: they are dragged from one to another. It
     covers all the screens, and each one shows its own windows. The program that holds it is `spread` in
     `crates/nexus-app/src/bar.rs`. -->
<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { tr } from '../tr'
  import { act, bar, deskName, every, icons, live, rise, wall, wantIcon, type Spread, type Wall } from './host.svelte'

  let box = $state<HTMLElement>()
  let all = $state<Spread[]>([])
  /** A window under the pointer: `over` is the desktop it would go to, one more than the last for a new one, and `on` the screen. */
  let held = $state<{ id: number; x: number; y: number; dx: number; dy: number; from: DOMRect; moving: boolean; over: number | null; on: number } | null>(null)
  let dropped = false
  let naming = $state<number | null>(null)

  const many = $derived(bar.desks.names.length)
  let screens = $state.raw<Wall>({ whole: [0, 0, 1, 1], screens: [] })
  let wide = $state(innerWidth)
  /** Where each screen is in the page. Its panel is as big as the texts of that screen. */
  const parts = $derived.by(() => {
    const by = wide / screens.whole[2]
    return screens.screens.map(({ place: [x, y, w, h], scale, main }) => {
      const zoom = scale * by
      const room = (w * by) / zoom - 130
      const across = Math.min(many, Math.max(1, Math.floor(room / 260)))
      return { x: (x - screens.whole[0]) * by, y: (y - screens.whole[1]) * by, w: w * by, h: h * by, zoom, main, card: Math.floor(Math.min(560, room / across - 10)) }
    })
  })
  /** The screen of a window; those out of all of them are on the main one. */
  function screenOf({ at: [x, y] }: Spread) {
    const its = screens.screens.findIndex(({ place: [left, top, w, h] }) => x >= left && x < left + w && y >= top && y < top + h)
    return its < 0 ? Math.max(0, screens.screens.findIndex((s) => s.main)) : its
  }
  const on = (at: number, screen: number) => all.filter((t) => (t.desk ?? bar.desks.now) === at && screenOf(t) === screen)
  /** Windows side by side, so that they all fit. */
  const beside = (n: number) => (n < 2 ? 1 : n < 5 ? 2 : n < 10 ? 3 : n < 17 ? 4 : 5)

  /** What was just moved takes a moment to be there. */
  let still = 0
  async function read() {
    const now = await every().catch(() => null)
    if (now && !held && Date.now() > still) {
      now.forEach((t) => wantIcon(t.path))
      if (JSON.stringify(now) !== JSON.stringify(all)) all = now
    }
  }
  $effect(() => {
    void [bar.desks, bar.tasks]
    untrack(read)
  })
  $effect(() => {
    const timer = setInterval(read, 1000)
    return () => clearInterval(timer)
  })

  const draw = () => {
    if (!box) return
    live([...box.querySelectorAll<HTMLElement>('[data-live]')].flatMap((el): [number, [number, number, number, number]][] => {
      const r = el.getBoundingClientRect()
      const panel = el.closest('.panel')?.getBoundingClientRect()
      // Windows would draw it outside of the panel too.
      return panel && (r.top < panel.top || r.bottom > panel.bottom) ? [] : [[Number(el.dataset.live), [r.x, r.y, r.width, r.height]]]
    }))
  }
  $effect(() => {
    void [parts, all.map((t) => `${t.id}${t.desk}${t.away}${t.at}`).join(), many, held?.dx, held?.dy]
    if (!box) return
    draw()
    const watch = new ResizeObserver(draw)
    box.querySelectorAll('.panel').forEach((panel) => watch.observe(panel))
    return () => watch.disconnect()
  })

  let seen = false
  $effect(() => {
    void (async () => {
      const [now] = await Promise.all([wall(), read()])
      if (now) screens = now
      await tick()
      await document.fonts.ready
      await rise()
      box?.focus()
      seen = true
    })()
  })
  /** `back`: nothing was chosen, the keyboard goes back to the window that had it. */
  function shut(back = true) {
    if (!seen) return
    seen = false
    act({ t: 'spread', back })
  }
  function pick(run: () => void) {
    run()
    shut(false)
  }
  function send(id: number, at: number, screen?: number) {
    const task = all.find((t) => t.id === id)
    if (!task || at > many) return
    let to: [number, number] | undefined
    if (screen !== undefined && screen !== screenOf(task)) {
      const [x, y, w, h] = screens.screens[screen].place
      to = [x + (w >> 1), y + (h >> 1)]
    }
    const same = (task.desk ?? bar.desks.now) === at
    if (same && !to) return
    if (!same) task.desk = at
    if (to) task.at = to
    still = Date.now() + 1000
    if (!same) act({ t: 'send', ids: [id], at: at === many ? null : at, stays: true, to })
    else act({ t: 'carry', id, to: to! })
  }
  function grab(e: PointerEvent, id: number) {
    if (e.button || !bar.sends) return
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    held = { id, x: e.clientX, y: e.clientY, dx: 0, dy: 0, from: (e.currentTarget as Element).querySelector('.view')!.getBoundingClientRect(), moving: false, over: null, on: 0 }
  }
  function drag(e: PointerEvent) {
    if (!held) return
    const [dx, dy] = [e.clientX - held.x, e.clientY - held.y]
    if (!held.moving && Math.hypot(dx, dy) < 6) return
    const under = document.elementsFromPoint(e.clientX, e.clientY).find((el) => el.matches('[data-desk]')) as HTMLElement | undefined
    Object.assign(held, { dx, dy, moving: true, over: under ? Number(under.dataset.desk) : null, on: Number(under?.dataset.screen ?? 0) })
  }
  function drop(save: boolean) {
    const it = held
    held = null
    if (!it?.moving) return
    if (save && it.over !== null) send(it.id, it.over, it.on)
    // The click that comes with letting go doesn't open the window.
    dropped = true
    setTimeout(() => (dropped = false))
  }
  function name(at: number, text: string) {
    naming = null
    if (text.trim() === bar.desks.names[at]) return
    bar.desks.names[at] = text.trim()
    act({ t: 'namedesk', at, name: text.trim() })
  }
  function keys(e: KeyboardEvent) {
    const its = document.activeElement as HTMLElement | null
    if (!box || its?.tagName === 'INPUT') return
    if (e.key === 'Escape') return shut()
    const id = Number(its?.dataset.window)
    if (id && e.key === 'Delete') act({ t: 'close', id })
    else if (id && bar.sends && /^[1-9]$/.test(e.key)) send(id, Number(e.key) - 1)
    else {
      const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]
      if (!step) return
      const buttons = [...box.querySelectorAll<HTMLElement>('[data-window], .go')]
      const now = buttons.indexOf(its!)
      buttons.at(now < 0 ? 0 : (now + step) % buttons.length)?.focus()
    }
    e.preventDefault()
  }
</script>

<svelte:window bind:innerWidth={wide} onkeydown={keys} onblur={() => shut(false)} oncontextmenu={(e) => e.preventDefault()} />
<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="wall" bind:this={box} tabindex="-1" onclick={(e) => (e.target as Element).matches('.wall, .screen') && shut()}>
{#each parts as part, screen (screen)}
<div class="screen" style:left="{part.x}px" style:top="{part.y}px" style:width="{part.w}px" style:height="{part.h}px">
<div class="panel" style:zoom={part.zoom} onscroll={draw}>
<div class="all" style:--wide="{part.card}px">
  {#each bar.desks.names as given, at (at)}
    {const its = $derived(on(at, screen))}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
    <section class={{ now: at === bar.desks.now, over: held?.moving && held.over === at && held.on === screen }} data-desk={at} data-screen={screen} aria-label={deskName(at)} onclick={(e) => e.target === e.currentTarget && pick(() => act({ t: 'desk', at }))}>
      <header>
        {#if naming === at && part.main}
          <form onsubmit={(e) => (e.preventDefault(), name(at, String(new FormData(e.currentTarget).get('name'))))}>
            <input name="name" value={given} maxlength="50" autocomplete="off" spellcheck="false" placeholder={tr('Desktop {0}', `${at + 1}`)} aria-label={tr('Name of the desktop')} onkeydown={(e) => e.key === 'Escape' && (e.stopPropagation(), (naming = null))} onblur={(e) => naming === at && name(at, e.currentTarget.value)} {@attach (e) => (e as HTMLInputElement).select()} />
          </form>
        {:else}
          <button class="go" aria-current={at === bar.desks.now} title={tr('Go to {0}', deskName(at))} onclick={() => pick(() => act({ t: 'desk', at }))}><b>{at + 1}</b><span>{deskName(at)}</span></button>
          {#if bar.named && part.main}<button class="quiet" onclick={() => (naming = at)} aria-label={tr('Rename {0}', deskName(at))} title={tr('Rename')}><i class="fa-solid fa-pen"></i></button>{/if}
          {#if many > 1 && part.main}<button class="quiet x" onclick={() => act({ t: 'closedesk', at, stays: true })} aria-label={tr('Close {0}', deskName(at))} title={tr('Close it: its windows go to the one next to it')}><i class="fa-solid fa-xmark"></i></button>{/if}
        {/if}
      </header>
      <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
      <div class="windows" style:--beside={beside(its.length)} onclick={(e) => e.target === e.currentTarget && pick(() => act({ t: 'desk', at }))}>
        {#each its as task (task.id)}
          {const moves = $derived(held?.moving && held.id === task.id)}
          <button
            class={['one', { moves }]} data-window={task.id} title={task.title}
            onpointerdown={(e) => grab(e, task.id)} onpointermove={drag} onpointerup={() => drop(true)} onpointercancel={() => drop(false)}
            onclick={() => dropped || pick(() => act({ t: 'visit', id: task.id }))}
            onmousedown={(e) => e.button === 1 && (e.preventDefault(), act({ t: 'close', id: task.id }))}
          >
            <span class="view">{#if icons[task.path]}<img src={icons[task.path]} alt="" draggable="false" />{:else}<i class="fa-solid fa-window-maximize"></i>{/if}{#if !task.away && !moves}<span data-live={task.id}></span>{/if}</span>
            <span class="name">{#if icons[task.path]}<img src={icons[task.path]} alt="" draggable="false" />{/if}<span>{task.title}</span></span>
          </button>
        {:else}<p>{tr('No windows here')}</p>{/each}
      </div>
    </section>
  {/each}
  <button class={['new', { over: held?.moving && held.over === many && held.on === screen }]} data-desk={many} data-screen={screen} onclick={() => act({ t: 'newdesk', stays: true })} aria-label={tr('New desktop')} title={tr('New desktop')}><i class="fa-solid fa-plus"></i></button>
</div>
{#if part.main}<footer>{bar.sends ? (parts.length > 1 ? tr('Drag a window to another desktop or another screen.') : tr('Drag a window to another desktop, or press its number.')) : tr('This version of Windows doesn’t let windows be moved from here.')}</footer>{/if}
</div>
</div>
{/each}
{#if held?.moving}
  {const task = $derived(all.find((t) => t.id === held!.id))}
  <div class="view flying" style:left="{held.from.x + held.dx}px" style:top="{held.from.y + held.dy}px" style:width="{held.from.width}px" style:height="{held.from.height}px">
    {#if task && icons[task.path]}<img src={icons[task.path]} alt="" />{/if}{#if task && !task.away}<span data-live={task.id}></span>{/if}
  </div>
{/if}
</div>

<style>
  .wall { position: fixed; inset: 0; outline: none; background: rgb(0 0 0 / 0.62); }
  /* Windows blurs the screens, and already makes them dark. */
  :global(:root.real) .wall { background: rgb(12 16 28 / 0.3); }
  .screen { position: absolute; display: grid; place-items: center; }
  .panel { max-width: 100%; max-height: 90%; padding: 12px; overflow-y: auto; }
  .all { display: flex; flex-wrap: wrap; justify-content: center; gap: 10px; }
  section { width: var(--wide); min-height: 190px; padding: 6px; display: flex; flex-direction: column; border-radius: 10px; background: var(--s1); cursor: pointer; }
  section:hover, .new:hover { background: var(--s2); }
  section, .new { box-shadow: inset 0 0 0 1px var(--s3); }
  section.now { box-shadow: inset 0 0 0 1px var(--blue); }
  section.over, .new.over { box-shadow: inset 0 0 0 2px var(--gold); }
  header { display: flex; align-items: center; gap: 2px; height: 34px; }
  form, .go { flex: 1; min-width: 0; }
  .go { height: 32px; padding: 0 8px; display: flex; align-items: center; gap: 9px; border-radius: 7px; text-align: left; font-weight: 600; }
  .go b { min-width: 22px; height: 22px; display: grid; place-items: center; border-radius: 6px; background: var(--s3); font-size: 12px; }
  .now .go b { background: var(--blue); color: var(--ink); }
  .go span, .name span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .quiet { width: 30px; height: 30px; border-radius: 7px; color: var(--dim); font-size: 12px; }
  .quiet:hover { background: var(--s3); }
  .x:hover { background: var(--bad); color: var(--on-bad); }
  input { width: 100%; height: 32px; padding: 0 9px; border-radius: 7px; border: 1px solid var(--blue); background: var(--s1); color: var(--tx); font: inherit; outline: none; }
  .windows { flex: 1; display: grid; grid-template-columns: repeat(var(--beside), minmax(0, 1fr)); align-content: start; gap: 4px; }
  .one { padding: 4px; border-radius: 8px; text-align: left; touch-action: none; }
  .one:hover { background: var(--s3); }
  .moves { opacity: 0.35; }
  .view.flying { position: fixed; z-index: 2; pointer-events: none; outline: 2px solid var(--gold); }
  .view { position: relative; display: grid; place-items: center; aspect-ratio: 16 / 9.4; border-radius: 6px; background: var(--bg); }
  /* Until the window is drawn over it, or if it's minimized. */
  .view img { width: 32px; height: 32px; opacity: 0.6; }
  .view > span { position: absolute; inset: 3px; }
  .view i { color: var(--dim); }
  .name { height: 24px; padding: 0 2px; display: flex; align-items: center; gap: 6px; font-size: 12px; }
  .name img { width: 14px; height: 14px; }
  p { grid-column: 1 / -1; align-self: center; padding-top: 48px; text-align: center; color: var(--dim); pointer-events: none; }
  .new { width: 56px; min-height: 190px; border-radius: 10px; background: var(--s1); color: var(--dim); font-size: 17px; }
  footer { width: fit-content; margin: 12px auto 0; padding: 7px 12px; border-radius: 8px; font-size: 12px; background: var(--s1); color: var(--dim); }
</style>
