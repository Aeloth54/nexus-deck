<script lang="ts">
  import { tr, locale } from '../tr'
  import { nameOf, tongues } from '../tongue'
  import { Arranger } from '../bar/arrange.svelte'
  import { bar as shown, icons, wantIcon, type Edge, type Pin } from '../bar/host.svelte'
  import { home, modules, stepped, ZONES, type Layout } from '../bar/modules'
  import Zones from '../bar/Zones.svelte'
  import { tick } from 'svelte'
  import { openMenu } from './context.svelte'
  import BarDesk from './BarDesk.svelte'
  import Places from './Places.svelte'
  import Reading from './Reading.svelte'
  import ProgramPicker, { type Program } from './ProgramPicker.svelte'
  import { edited, read as fetched, save, type Monitor } from './bar.svelte'

  const bar = $derived(edited.bar)
  const monitors = $derived(edited.monitors)
  const layouts = $derived(edited.layouts)
  let choosing = $state(false)
  const read = () => fetched(() => !!dragged || !!arrange.held)
  async function pins(list: Pin[]) {
    bar!.pins = list
    await save()
    // Until it's saved Nexus doesn't give the icon of a new one.
    list.forEach((p) => wantIcon(p.path, true))
  }
  function pin(p: Program) {
    if (!bar!.pins.some((b) => b.path === p.path)) pins([...bar!.pins, { name: p.name, path: p.path, exe: p.exe }])
  }

  const tabs = [['content', tr('Content#bar')], ['look', tr('Look#bar')], ['windows', tr('Windows#open')]] as const
  const has = (id: string) => ZONES.some((z) => bar![z].includes(id))

  const looks = [['fixed', tr('Attached to the edge')], ['floating', tr('Floating')], ['pieces', tr('Floating, in pieces')]] as const
  const where = (m: Monitor): Edge | undefined => (Object.keys(bar!.screens).length ? bar!.screens[m.id] : m.primary ? 'top' : undefined)
  const edges = $derived(bar ? Object.fromEntries(monitors.flatMap((m) => { const e = where(m); return e ? [[m.id, e]] : [] })) : {})
  function put(all: Record<string, Edge>) {
    // From here on the choice is written for every screen; those not connected now keep theirs.
    const away = Object.entries(bar!.screens).filter(([id]) => !monitors.some((m) => m.id === id))
    bar!.screens = { ...Object.fromEntries(away), ...all }
    save()
  }
  /** Two screens of the same model are told apart by where they are. */
  function titled(m: Monitor) {
    const same = monitors.filter((o) => o.name === m.name).sort((a, b) => a.place.x - b.place.x || a.place.y - b.place.y)
    if (same.length < 2) return m.name
    if (same.length === 2 && same[0].place.x !== same[1].place.x) return m === same[0] ? tr('{0}, left', m.name) : tr('{0}, right', m.name)
    return `${m.name} ${same.indexOf(m) + 1}`
  }
  const screens = $derived(monitors.map((m) => ({ ...m, title: titled(m) })))

  // ---- The bar as it is, to arrange
  $effect(() => {
    if (!bar) return
    const main = monitors.find((m) => m.primary && where(m)) ?? monitors.find(where)
    const { look, start, center, end, pins, city } = bar
    Object.assign(shown, { edge: (main && where(main)) ?? 'top', look, start, center, end, pins, city, menu: true })
  })
  const upright = $derived(shown.edge === 'left' || shown.edge === 'right')
  let strip = $state<HTMLElement>()
  let out = $state<HTMLElement>()
  function lay(next: Layout) {
    Object.assign(bar!, next)
    save()
  }
  const arrange = new Arranger({ now: () => bar!, box: () => strip, out: () => out, upright: () => upright, save: lay })
  const unused = $derived.by(() => {
    const now = arrange.layout ?? bar
    return now ? Object.keys(modules).filter((m) => !ZONES.some((z) => now[z].includes(m))) : []
  })
  const add = (id: string) => arrange.add(id, home(id))
  /** The pinned app being dragged. */
  let dragged = $state<Pin | null>(null)
  let before: Pin[] = []
  let landed = false
  /** Let go elsewhere, or with Esc, everything goes back. */
  function letGo() {
    if (landed) pins(bar!.pins)
    else bar!.pins = before
    dragged = null
  }
  function over(e: DragEvent, p: Pin) {
    if (!dragged) return
    e.preventDefault()
    const list = bar!.pins
    const [from, to] = [list.indexOf(dragged), list.indexOf(p)]
    if (from < 0 || from === to) return
    // Only past its middle, or two of different widths would keep trading places.
    const r = (e.currentTarget as Element).getBoundingClientRect()
    if (from < to ? e.clientX < r.left + r.width / 2 : e.clientX > r.left + r.width / 2) return
    const others = list.filter((o) => o !== dragged)
    others.splice(to, 0, dragged)
    bar!.pins = others
  }
  function pinMenu(e: MouseEvent, p: Pin) {
    const at = bar!.pins.indexOf(p)
    const shift = (by: number) => {
      const list = bar!.pins.filter((o) => o !== p)
      list.splice(at + by, 0, p)
      pins(list)
    }
    openMenu(e, [
      { icon: 'fa-solid fa-chevron-left', name: tr('Move left'), off: !at, run: () => shift(-1) },
      { icon: 'fa-solid fa-chevron-right', name: tr('Move right'), off: at === bar!.pins.length - 1, run: () => shift(1) },
      null,
      { icon: 'fa-solid fa-link-slash', name: tr('Remove from the bar'), bad: true, run: () => pins(bar!.pins.filter((o) => o.path !== p.path)) },
    ])
  }
  /** The menu of a piece, on its preview. */
  function pieceMenu(e: MouseEvent) {
    const id = (e.target as Element).closest<HTMLElement>('[data-id]')?.dataset.id
    if (!id) return
    openMenu(e, [
      ...(options[id] ? [{ icon: 'fa-solid fa-sliders', name: tr('Its options'), run: () => reach(id) }, null] : []),
      { icon: 'fa-solid fa-chevron-left', name: tr('Move back'), run: () => lay(stepped(bar!, id, -1)) },
      { icon: 'fa-solid fa-chevron-right', name: tr('Move forward'), run: () => lay(stepped(bar!, id, 1)) },
      null,
      { icon: 'fa-solid fa-xmark', name: tr('Take off the bar'), bad: true, run: () => arrange.remove(id) },
    ])
  }
  /** Where what can be chosen of a piece is on this page. */
  const options: Record<string, string> = { weather: 'o-weather', media: 'o-words', dictate: 'o-dictate', apps: 'o-apps', start: 'o-start' }
  /** Goes to its options, and marks them for a moment. */
  async function reach(id: string) {
    if (!options[id]) return
    edited.tab = id === 'start' ? 'look' : 'content'
    await tick()
    const there = document.getElementById(options[id])
    there?.scrollIntoView({ block: 'center', behavior: 'smooth' })
    there?.animate([{ background: 'var(--s3)' }, { background: 'transparent' }], 1400)
  }
  /** A click on a piece, not a drag. */
  let pressed: { x: number; y: number } | null = null
  function press(e: MouseEvent) {
    const id = (e.target as Element).closest<HTMLElement>('[data-id]')?.dataset.id
    const still = pressed && Math.hypot(e.clientX - pressed.x, e.clientY - pressed.y) < 5
    if (id && still && !(e.target as Element).closest('button.off')) reach(id)
  }
  read()
  // The apps are also pinned from the bar itself.
  $effect(() => {
    const timer = setInterval(read, 2000)
    return () => clearInterval(timer)
  })
</script>

<section>
  <header>
    <h1>{tr('Bar')}</h1>
    {#if bar}<label>{bar.on ? tr('On#ai') : tr('Off#ai')}<input class="sw" type="checkbox" role="switch" aria-label={tr('Show the Nexus bar on the PC')} bind:checked={bar.on} onchange={save} /></label>{/if}
  </header>
  {#if !bar || !monitors.length}<Reading text={tr('Reading the screens…')} why={edited.why} again={read} />
  {:else}
    <div class="tabs">
      {#each tabs as [id, name] (id)}<button aria-pressed={edited.tab === id} onclick={() => (edited.tab = id)}>{name}</button>{/each}
    </div>
    {#if !bar.on}<p>{tr('The bar is off. You can prepare it here and turn it on when it’s ready.')}</p>{/if}
    {#if edited.tab === 'content'}
    <h2>{tr('Your bar')}</h2>
    <p>{tr('Drag the pieces where you want them. To take one off, drag it below or press its ×. A click on a piece goes to its options.')}</p>
    <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
    <div class={['mock deck', shown.edge, { upright }]} onpointerdown={(e) => (pressed = { x: e.clientX, y: e.clientY })} onclick={press} oncontextmenu={pieceMenu}><Zones bind:box={strip} edit={arrange} sample /></div>
    <div class="out" bind:this={out} role="group" aria-label={tr('Not on the bar')}>
      <small>{tr('Not on the bar')}</small>
      {#each unused as id (id)}
        <button class={{ held: arrange.held === id }} onpointerdown={(e) => arrange.down(e, id)} onclick={() => unused.includes(id) && add(id)} aria-label={tr('Add {0}', modules[id][0])} title={tr('Drag it onto the bar, or click to add it')}><i class="fa-solid {modules[id][1]}"></i> {modules[id][0]}</button>
      {:else}<small>{tr('Everything is on the bar.')}</small>{/each}
    </div>
    <h2 id="o-apps">{tr('Pinned apps')}</h2>
    <article class="pins"><div class="those" role="list">
      {#each bar.pins as p (p.path)}
        <div class={['chip', { away: dragged?.path === p.path }]} role="listitem" title={p.name} oncontextmenu={(e) => pinMenu(e, p)} draggable="true" ondragstart={(e) => { dragged = p; before = [...bar!.pins]; landed = false; e.dataTransfer!.effectAllowed = 'move'; e.dataTransfer!.setData('text/plain', p.name) }} ondragover={(e) => over(e, p)} ondrop={(e) => (e.preventDefault(), (landed = true))} ondragend={letGo}>
          {#if icons[p.path]}<img src={icons[p.path]} alt="" draggable="false" />{:else}<i class="fa-solid fa-window-maximize"></i>{/if}<span>{p.name}</span><button class="quiet" onclick={() => pins(bar!.pins.filter((o) => o.path !== p.path))} aria-label={tr('Remove {0}', p.name)}><i class="fa-solid fa-xmark"></i></button></div>
      {/each}
      </div><button onclick={() => (choosing = true)}><i class="fa-solid fa-plus"></i> {tr('Add an app')}</button>
    </article>
    {#if has('weather') || has('media') || has('dictate')}
      <h2>{tr('Options of the pieces')}</h2>
      <article class="rows">
        {#if has('weather')}
          <label id="o-weather">
            <i class="fa-solid fa-cloud-sun"></i>
            <span><b>{tr('City of the weather')}</b><small>{tr('The city name is sent to open-meteo.com.')}</small></span>
            <input class="city" value={bar.city} maxlength="80" placeholder={tr('Your city')} onchange={(e) => ((bar!.city = e.currentTarget.value.trim()), save())} />
          </label>
        {/if}
        {#if has('media')}<span id="o-words"></span>{@render choice('words', tr('Lyrics in the music panel'), tr('Title and artist of what plays are sent to lrclib.net, which has the words.'), 'fa-music')}{/if}
        {#if has('dictate')}
          <label id="o-dictate">
            <i class="fa-solid fa-microphone-lines"></i>
            <span><b>{tr('Language you speak')}</b><small>{tr('To dictate with the voice typing of Windows.')} {tr('It needs its keyboard in Windows.')}</small></span>
            <select bind:value={bar.tongue} onchange={save}>
              <option value="">{tr('The one of Nexus')}</option>
              {#each tongues as tag (tag)}<option value={tag}>{nameOf(tag, locale)}</option>{/each}
            </select>
          </label>
        {/if}
      </article>
    {/if}
    {:else if edited.tab === 'look'}
    <h2>{tr('Where')}</h2>
    <article class="where"><BarDesk {screens} where={edges} onchange={put} /></article>
    <h2>{tr('Style')}</h2>
    <div class="looks" role="group" aria-label={tr('Look#bar')}>
      {#each looks as [look, name] (look)}
        <button aria-pressed={bar.look === look} onclick={() => ((bar!.look = look), save())}>
          <span class={['sample', look]}><i></i><i></i><i></i></span>{name}
        </button>
      {/each}
    </div>
    <article class="rows">
      {@render choice('tint', tr('Colors of the music'), tr('While something plays, the bar takes the colors of its cover.'))}
    </article>
    <h2>{tr('Behavior')}</h2>
    <article class="rows">
      {@render choice('alone', tr('Hide the Windows taskbar'), tr('It comes back when you turn the bar off, or if Nexus stops.'))}
      {@render choice('hide', tr('Hide the bar by itself'), tr('It comes back when the mouse touches its edge.'))}
      {@render choice('levels', tr('Show the levels of the faders'), tr('When you move a physical fader, what it changes appears next to the bar for a moment.'))}
    </article>
    <h2 id="o-start">{tr('Start menu')}</h2>
    <article class="rows">
      <label>
        <span><b>{tr('Where it is')}</b></span>
        <select bind:value={bar.start_on} onchange={save}>
          <option value="">{tr('Main screen')}</option>
          {#each screens.filter((m) => edges[m.id]) as m (m.id)}<option value={m.id}>{m.title}{m.primary ? tr(', main') : ''}</option>{/each}
          <option value="*">{tr('Every screen with a bar')}</option>
        </select>
      </label>
      <label>
        <span><b>{tr('How it opens')}</b></span>
        <select bind:value={bar.start_center} onchange={save}>
          <option value={false}>{tr('Next to its icon')}</option>
          <option value={true}>{tr('In the middle of the screen')}</option>
        </select>
      </label>
      {#if bar.start_center}{@render choice('bare', tr('Only the search, until something is written'), tr('Without the pinned apps, the last files and the list of the apps. Win+S always opens it like this.'))}{/if}
    </article>
    {:else}
    <h2>{tr('Places for the windows')}</h2>
    <article class="rows">
      {@render choice('snap', tr('Drag a window to the top of the screen to choose its place'), tr('It takes the place of the panel of Windows, which comes back when you turn this off or close the bar.'))}
      {#if bar.snap}
        <div class="part"><Places {screens} where={edges} ready={layouts} chosen={bar.layouts} onchange={(all) => { bar!.layouts = all; save() }} /></div>
      {/if}
    </article>
    {#if bar.look !== 'fixed'}
      <h2>{tr('Space between the windows')}</h2>
      <article class="rows">
        {@render choice('gaps', tr('The windows float too'), tr('Maximized or side by side, they keep the same gap as the bar from the edges and from each other.'))}
      </article>
    {/if}
    {/if}
  {/if}
</section>
{#snippet choice(key: 'alone' | 'hide' | 'levels' | 'tint' | 'words' | 'gaps' | 'snap' | 'bare', name: string, about: string, icon = '')}
  <label>{#if icon}<i class="fa-solid {icon}"></i>{/if}<span><b>{name}</b><small>{about}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={bar![key]} onchange={save} /></label>
{/snippet}
<svelte:window onpointermove={arrange.move} onpointerup={arrange.up} onpointercancel={arrange.up} />
{#if choosing}<ProgramPicker onpick={pin} onclose={() => (choosing = false)} />{/if}

<style>
  .where, .pins { padding: 16px; }
  .looks, .mock, .out { width: 100%; }
  .looks { max-width: var(--wide); }
  .looks { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; }
  .looks button { height: auto; padding: 12px; display: grid; gap: 10px; background: var(--s1); }
  .looks [aria-pressed='true'] { outline: 2px solid var(--gold); outline-offset: -2px; }
  .sample { height: 64px; border-radius: 6px; background: var(--s3); overflow: hidden; display: flex; align-items: start; }
  .sample i { flex: 1; height: 12px; background: var(--gold); }
  .sample.floating, .sample.pieces { padding: 6px; }
  .floating i:first-child { border-radius: 4px 0 0 4px; }
  .floating i:last-child { border-radius: 0 4px 4px 0; }
  .sample.pieces { justify-content: space-between; }
  .pieces i { flex: 0 0 26%; border-radius: 4px; }
  small { color: var(--dim); }
  .city { width: 220px; }
  .mock { position: relative; height: 104px; border-radius: var(--r); overflow: auto; background: linear-gradient(120deg, #22344a, #3b2f4a 60%, #4a3a2c); }
  .mock.upright { height: 620px; max-width: 420px; }
  .out { min-height: 58px; padding: 10px 14px; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; border: 1px dashed var(--s3); border-radius: var(--r); }
  .out button { cursor: grab; touch-action: none; }
  .out i { width: 16px; margin-right: 4px; color: var(--blue); }
  .out .held { outline: 2px solid var(--gold); outline-offset: -2px; }
  .chip { display: flex; align-items: center; gap: 8px; min-height: 38px; padding-left: 10px; border-radius: 7px; background: var(--s2); cursor: grab; }
  .chip img, .chip > i { width: 20px; height: 20px; }
  .chip > i { display: grid; place-items: center; color: var(--dim); }
  .chip .quiet { width: 24px; padding: 0; margin-right: 4px; font-size: 11px; }
  .away { opacity: 0.4; }
  .pins, .those { display: flex; flex-wrap: wrap; gap: 8px; }
</style>
