<script lang="ts">
  import { tr, locale } from '../tr'
  import { nameOf, tongues } from '../tongue'
  import { Arranger } from '../bar/arrange.svelte'
  import { bar as shown, icons, wantIcon, type Edge, type Pin } from '../bar/host.svelte'
  import { home, modules, moved, ZONES, type Layout } from '../bar/modules'
  import Zones from '../bar/Zones.svelte'
  import BarDesk from './BarDesk.svelte'
  import Places from './Places.svelte'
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
  const add = (id: string) => lay(moved(bar!, id, home(id), id === 'start' ? 0 : undefined))
  /** The pinned app being dragged. */
  let dragged = $state<Pin | null>(null)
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
  {#if !bar || !monitors.length}<p role="status">{tr('Reading the screens…')}</p>
  {:else}
    <div class="tabs">
      {#each tabs as [id, name] (id)}<button aria-pressed={edited.tab === id} onclick={() => (edited.tab = id)}>{name}</button>{/each}
    </div>
    {#if !bar.on}<p>{tr('The bar is off. You can prepare it here and turn it on when it’s ready.')}</p>{/if}
    {#if edited.tab === 'content'}
    <h2>{tr('Your bar')}</h2>
    <p>{tr('Drag the pieces where you want them. To take one off, drag it below or press its ×.')}</p>
    <div class={['mock deck', shown.edge, { upright }]}><Zones bind:box={strip} edit={arrange} sample /></div>
    <div class="out" bind:this={out} role="group" aria-label={tr('Not on the bar')}>
      <small>{tr('Not on the bar')}</small>
      {#each unused as id (id)}
        <button class={{ held: arrange.held === id }} onpointerdown={(e) => arrange.down(e, id)} onclick={() => unused.includes(id) && add(id)} aria-label={tr('Add {0}', modules[id][0])} title={tr('Drag it onto the bar, or click to add it')}><i class="fa-solid {modules[id][1]}"></i> {modules[id][0]}</button>
      {:else}<small>{tr('Everything is on the bar.')}</small>{/each}
    </div>
    <h2>{tr('Pinned apps')}</h2>
    <article class="pins" role="list">
      {#each bar.pins as p (p.path)}
        <div class={['chip', { away: dragged?.path === p.path }]} role="listitem" title={p.name} draggable="true" ondragstart={(e) => { dragged = p; e.dataTransfer!.effectAllowed = 'move'; e.dataTransfer!.setData('text/plain', p.name) }} ondragover={(e) => over(e, p)} ondrop={(e) => e.preventDefault()} ondragend={() => { if (dragged) pins(bar!.pins); dragged = null }}>
          {#if icons[p.path]}<img src={icons[p.path]} alt="" draggable="false" />{:else}<i class="fa-solid fa-window-maximize"></i>{/if}<span>{p.name}</span><button class="quiet" onclick={() => pins(bar!.pins.filter((o) => o.path !== p.path))} aria-label={tr('Remove {0}', p.name)}><i class="fa-solid fa-xmark"></i></button></div>
      {/each}
      <button onclick={() => (choosing = true)}><i class="fa-solid fa-plus"></i> {tr('Add an app')}</button>
    </article>
    {#if has('weather') || has('media') || has('dictate')}
      <h2>{tr('Options of the pieces')}</h2>
      <article class="rows">
        {#if has('weather')}
          <label>
            <i class="fa-solid fa-cloud-sun"></i>
            <span><b>{tr('City of the weather')}</b><small>{tr('The city name is sent to open-meteo.com.')}</small></span>
            <input class="city" value={bar.city} maxlength="80" placeholder={tr('Your city')} onchange={(e) => ((bar!.city = e.currentTarget.value.trim()), save())} />
          </label>
        {/if}
        {#if has('media')}{@render choice('words', tr('Lyrics in the music panel'), tr('Title and artist of what plays are sent to lrclib.net, which has the words.'), 'fa-music')}{/if}
        {#if has('dictate')}
          <label>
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
    </article>
    <h2>{tr('Start menu')}</h2>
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
          <option value={true}>{tr('In the middle of the screen, only the search')}</option>
        </select>
      </label>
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
{#snippet choice(key: 'alone' | 'hide' | 'tint' | 'words' | 'gaps' | 'snap', name: string, about: string, icon = '')}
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
  .pins { display: flex; flex-wrap: wrap; gap: 8px; }
</style>
