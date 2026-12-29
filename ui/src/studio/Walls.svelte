<script lang="ts">
  import { tr } from '../tr'
  // The wallpaper groups, and which part of every photo ends up on the screens.
  import { onDestroy, tick } from 'svelte'
  import { SvelteMap } from 'svelte/reactivity'
  import { toast } from '../link.svelte'
  import { openMenu } from './context.svelte'
  import { around, desk, hold, read, release, save, title, type Place, type View, type WallSet } from './monitors.svelte'
  import { api, attempt } from './store.svelte'

  const now = $derived(desk.now!)
  const monitors = $derived(now.monitors)
  const sets = $derived(now.settings.sets)
  let picked = $state<string | null>(null)
  const set = $derived(sets.find((s) => s.id === picked) ?? sets.find((s) => s.id === now.settings.active) ?? sets[0])
  const active = $derived(!!set && now.settings.active === set.id)
  const every: [number, string][] = [[0, tr('never')], [1, tr('every minute')], [5, tr('every 5 minutes')], [15, tr('every 15 minutes')], [30, tr('every 30 minutes')], [60, tr('every hour')], [180, tr('every 3 hours')], [1440, tr('every day')]]

  // --- Photos
  /** The photos of every source, by the chosen path. */
  const lists = new SvelteMap<string, string[]>()
  const sizes = new SvelteMap<string, number>()
  const keys = $derived(!set ? [] : set.span ? [''] : monitors.map((m) => m.id))
  /** One picture or folder for all the screens. */
  const shared = $derived(!!set && (set.span || set.same))
  /** Where the picture of a screen comes from. */
  const from = (key: string) => (shared ? '' : key)
  /** The photos being looked at here; the others are those on the PC. */
  let browsed = $state<Record<string, string>>({})
  $effect(() => {
    for (const key of keys) {
      const source = set?.sources[from(key)]
      if (!source || lists.has(source)) continue
      lists.set(source, [])
      api<string[]>(`screens/photos?${new URLSearchParams({ set: set.id, key: from(key) })}`).then((l) => lists.set(source, l)).catch((e: Error) => {
        lists.delete(source)
        toast(e.message)
      })
    }
  })
  const photos = (key: string) => lists.get(set?.sources[from(key)] ?? '') ?? []
  function photo(key: string): string | undefined {
    const all = photos(key)
    return [browsed[from(key)], active ? now.shown[key] : undefined].find((f) => f && all.includes(f)) ?? all[0]
  }
  const link = (file: string) => `/api/screens/preview?file=${encodeURIComponent(file)}`
  const base = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path

  // First the proportion, then the photo: otherwise it would look squashed for a moment.
  const asked = new Set<string>()
  $effect(() => {
    for (const file of keys.map(photo)) {
      if (!file || asked.has(file)) continue
      asked.add(file)
      const image = new Image()
      image.onload = () => sizes.set(file, image.naturalWidth / image.naturalHeight)
      image.onerror = () => toast(tr('“{0}” won’t open', base(file)))
      image.src = link(file)
    }
  })

  // --- Moving and enlarging
  let chosen = $state('')
  const key = $derived(keys.includes(chosen) ? chosen : (monitors.find((m) => m.primary && keys.includes(m.id))?.id ?? keys[0] ?? ''))
  const loaded = (file?: string) => (file && sizes.has(file) ? file : undefined)
  const here = $derived(photo(key))
  const center: View = { zoom: 1, x: 0.5, y: 0.5 }
  const viewOf = (key: string, file?: string): View => (file && set?.views[key]?.[file]) || center
  const view = $derived(viewOf(key, here))

  const all = $derived(around(monitors.map((m) => m.place)))
  let width = $state(800)
  // A little margin, to see what stays out.
  const TALL = 340
  const scale = $derived(Math.min((width * 0.84) / all.w, (TALL * 0.72) / all.h))
  const place = (p: Place) => ({ x: (p.x - all.x - all.w / 2) * scale + width / 2, y: (p.y - all.y - all.h / 2) * scale + TALL / 2, w: p.w * scale, h: p.h * scale })
  const spaceOf = (key: string) => place(key ? monitors.find((m) => m.id === key)!.place : all)
  const clamp = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v))
  /** Where the whole photo falls, given that it must always cover everything. */
  function whole(key: string, file: string) {
    const s = spaceOf(key)
    const ratio = sizes.get(file) ?? s.w / s.h
    const v = viewOf(key, file)
    const w = Math.max(s.w, s.h * ratio) * clamp(v.zoom, 1, 8)
    const h = w / ratio
    const x = clamp(v.x, s.w / 2 / w, 1 - s.w / 2 / w)
    const y = clamp(v.y, s.h / 2 / h, 1 - s.h / 2 / h)
    return { x: s.x + s.w / 2 - x * w, y: s.y + s.h / 2 - y * h, w, h, at: { x, y } }
  }
  const css = (r: Place, dx = 0, dy = 0) => `left: ${r.x - dx}px; top: ${r.y - dy}px; width: ${r.w}px; height: ${r.h}px`

  let later = 0
  /** A single save when the moving stops. */
  function change(next: View, wait = 0) {
    if (!here) return
    const plain = next.zoom === 1 && next.x === 0.5 && next.y === 0.5
    const views = { ...set.views[key] }
    if (plain) delete views[here]
    else views[here] = next
    set.views[key] = views
    if (!later) hold()
    clearTimeout(later)
    later = window.setTimeout(flush, wait)
  }
  function flush() {
    if (!later) return
    clearTimeout(later)
    later = 0
    release()
    save()
  }
  onDestroy(flush)
  /** Enlarges keeping still the point under the mouse, or the center. */
  function resize(zoom: number, px?: number, py?: number) {
    if (!here) return
    const s = spaceOf(key)
    const r = whole(key, here)
    const [cx, cy] = [s.x + s.w / 2, s.y + s.h / 2]
    const [ax, ay] = [px ?? cx, py ?? cy]
    const to = clamp(zoom, 1, 4)
    const grow = to / clamp(view.zoom, 1, 8)
    const x = (ax - r.x) / r.w + (cx - ax) / (r.w * grow)
    const y = (ay - r.y) / r.h + (cy - ay) / (r.h * grow)
    change({ zoom: to, x, y }, 500)
  }
  let stage = $state<HTMLElement>()
  let drag: { x: number; y: number; from: { x: number; y: number }; w: number; h: number; moved: boolean } | null = null
  function down(e: PointerEvent, id: string) {
    if (e.button) return
    if (!set.span) chosen = id
    if (!here) return
    flush()
    const r = whole(key, here)
    drag = { x: e.clientX, y: e.clientY, from: r.at, w: r.w, h: r.h, moved: false }
    stage!.setPointerCapture(e.pointerId)
    hold()
  }
  function move(e: PointerEvent) {
    if (!drag || !here) return
    const s = spaceOf(key)
    const { w, h } = drag
    if (!drag.moved && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 3) return
    drag.moved = true
    const x = clamp(drag.from.x - (e.clientX - drag.x) / w, s.w / 2 / w, 1 - s.w / 2 / w)
    const y = clamp(drag.from.y - (e.clientY - drag.y) / h, s.h / 2 / h, 1 - s.h / 2 / h)
    set.views[key] = { ...set.views[key], [here]: { zoom: view.zoom, x, y } }
  }
  function up() {
    if (!drag) return
    const { moved } = drag
    drag = null
    release()
    if (moved) save()
  }
  function wheel(e: WheelEvent) {
    if (!here || drag) return
    e.preventDefault()
    const r = stage!.getBoundingClientRect()
    resize(view.zoom * (e.deltaY < 0 ? 1.08 : 1 / 1.08), e.clientX - r.left, e.clientY - r.top)
  }
  function arrows(e: KeyboardEvent) {
    const step = { ArrowLeft: [1, 0], ArrowRight: [-1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key]
    if (!step || !here) return
    e.preventDefault()
    const { at } = whole(key, here)
    change({ zoom: view.zoom, x: at.x - step[0] * 0.01, y: at.y - step[1] * 0.01 }, 500)
  }
  function turn(by: number) {
    const all = photos(key)
    browsed[from(key)] = all[(all.indexOf(here!) + by + all.length) % all.length]
  }
  async function show() {
    await attempt(api('screens/show', 'POST', { key: from(key), file: here }))
    delete browsed[from(key)]
    setTimeout(read, 1200)
  }

  // --- Groups
  function open(id: string) {
    flush()
    picked = id
    browsed = {}
  }
  function add(from?: WallSet) {
    const id = crypto.randomUUID()
    const fresh: WallSet = { id, name: tr('Wallpapers {0}', sets.length + 1), span: false, same: false, sources: {}, minutes: 0, shuffle: false, views: {} }
    now.settings.sets.push(from ? { ...$state.snapshot(from), id, name: tr('{0} copy', from.name) } : fresh)
    open(id)
    save()
  }
  function remove(s: WallSet) {
    now.settings.sets = now.settings.sets.filter((o) => o.id !== s.id)
    if (now.settings.active === s.id) now.settings.active = null
    save()
    toast(tr('Group “{0}” deleted', s.name))
  }
  function use(id: string | null) {
    flush()
    now.settings.active = id
    save()
  }
  async function rename(id: string) {
    open(id)
    await tick()
    document.querySelector<HTMLInputElement>('#wname')?.select()
  }
  function context(e: MouseEvent, s: WallSet) {
    const on = now.settings.active === s.id
    openMenu(e, [
      on ? { icon: 'fa-solid fa-stop', name: tr('Stop changing wallpapers'), run: () => use(null) } : { icon: 'fa-solid fa-play', name: tr('Use'), off: !Object.keys(s.sources).length, run: () => use(s.id) },
      null,
      { icon: 'fa-solid fa-pen', name: tr('Rename'), run: () => rename(s.id) },
      { icon: 'fa-solid fa-clone', name: tr('Duplicate'), run: () => add(s) },
      null,
      { icon: 'fa-solid fa-trash', name: tr('Delete'), bad: true, run: () => remove(s) },
    ])
  }
  async function source(id: string, kind: 'picture' | 'folder') {
    const s = set
    hold()
    const path = (await attempt(api<{ path: string | null }>(`choose/${kind}`, 'POST')))?.path
    if (path) {
      // After the wait the real group is taken again.
      const target = now.settings.sets.find((o) => o.id === s.id)
      if (target) {
        target.sources[id] = path
        lists.delete(path)
        delete browsed[id]
        chosen = id
        await save()
      }
    }
    release()
  }
  /** The same picture everywhere, or one each: the choice made before isn't lost. */
  function match(same: boolean) {
    flush()
    browsed = {}
    const { sources } = set
    if (same && !sources[''] && sources[key]) sources[''] = sources[key]
    if (!same && sources[''] && !monitors.some((m) => sources[m.id])) for (const m of monitors) sources[m.id] = sources['']
    set.same = same
    save()
  }
  function clear(id: string) {
    delete set.sources[id]
    save()
  }
  const next = async () => {
    browsed = {}
    await attempt(api('screens/next', 'POST'))
    setTimeout(read, 1200)
  }
</script>

<h2>{tr('Groups of wallpapers')}</h2>
<div class="tabs">
  {#each sets as s (s.id)}
    <button aria-pressed={s.id === set?.id} onclick={() => open(s.id)} oncontextmenu={(e) => context(e, s)}>
      {s.name}{#if now.settings.active === s.id}<i class="fa-solid fa-circle-check" title={tr('In use')}></i>{/if}
    </button>
  {/each}
  <button onclick={() => add()}><i class="fa-solid fa-plus"></i> {tr('New group')}</button>
</div>
{#if now.error}<p class="bad" role="alert">{now.error}</p>{/if}

{#if set}
  <div class="row head">
    <input id="wname" class="grow" value={set.name} aria-label={tr('Group name')} onchange={(e) => { set.name = e.currentTarget.value.trim() || set.name; save() }} />
    <button aria-pressed={set.span} class="choice" onclick={() => { flush(); set.span = true; save() }}>{tr('One across all')}</button>
    <button aria-pressed={!set.span} class="choice" onclick={() => { flush(); set.span = false; save() }}>{tr('One per screen')}</button>
    {#if active}<button onclick={() => use(null)}>{tr('Stop changing wallpapers')}</button>
    {:else}<button class="main" disabled={!Object.keys(set.sources).length} onclick={() => use(set.id)}>{tr('Use')}</button>{/if}
  </div>

  <article>
    <div bind:clientWidth={width}></div>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class={['stage', { full: here }]} bind:this={stage} style:height="{TALL}px" tabindex="0" role="group" aria-label={tr('Picture behind the screens: drag it, or use the arrow keys')}
      onpointerdown={(e) => down(e, key)} onpointermove={move} onpointerup={up} onpointercancel={up} onwheel={wheel} onkeydown={arrows}
    >
      {#if here && loaded(here)}<img class="out" src={link(here)} alt="" draggable="false" style={css(whole(key, here))} />{/if}
      {#each monitors as m (m.id)}
        {@render screen(m.id, set.span ? '' : m.id, title(m), place(m.place), loaded(photo(set.span ? '' : m.id)))}
      {/each}
    </div>
    {#if here}
      <div class="row">
        {#if photos(key).length > 1}
          <button class="quiet" onclick={() => turn(-1)} aria-label={tr('Previous picture')}><i class="fa-solid fa-chevron-left"></i></button>
          <button class="quiet" onclick={() => turn(1)} aria-label={tr('Next picture')}><i class="fa-solid fa-chevron-right"></i></button>
        {/if}
        <span class="path" title={here}>{base(here)}{photos(key).length > 1 ? tr(', {0} of {1}', photos(key).indexOf(here) + 1, photos(key).length) : ''}</span>
        {#if active && now.shown[key] !== here}<button onclick={show}>{tr('Show on the PC')}</button>{/if}
        <label class="size">{tr('Size')} <input type="range" min="100" max="400" value={view.zoom * 100} oninput={(e) => resize(+e.currentTarget.value / 100)} /></label>
        <span class="value">{Math.round(view.zoom * 100)}%</span>
        <button disabled={view === center} onclick={() => change(center)}>{tr('Center')}</button>
      </div>
      <p>{tr('Drag the picture to move it, use the wheel to enlarge it. Nexus remembers how you placed each one.')}</p>
    {/if}
  </article>

  <article class="sources">
    {#if !set.span && monitors.length > 1}
      <div class="row first">
        <button aria-pressed={!set.same} class="choice" onclick={() => match(false)}>{tr('Different pictures')}</button>
        <button aria-pressed={set.same} class="choice" onclick={() => match(true)}>{tr('The same on every screen')}</button>
      </div>
    {/if}
    {#each shared ? [['', tr('All the screens')]] : monitors.map((m) => [m.id, title(m)]) as [id, name] (id)}
      <div class="row">
        <button class={['quiet', 'name', { on: id === key && !shared }]} onclick={() => (chosen = id)}>{name}</button>
        <span class="path" title={set.sources[id]}>{set.sources[id] ? base(set.sources[id]) : id ? tr('stays as it is') : tr('to choose')}</span>
        {#if set.sources[id]}<button class="quiet" onclick={() => clear(id)} aria-label={tr('Remove the picture of {0}', name)}><i class="fa-solid fa-xmark"></i></button>{/if}
        <button onclick={() => source(id, 'picture')}>{tr('Picture…')}</button>
        <button onclick={() => source(id, 'folder')}>{tr('Folder…')}</button>
      </div>
    {/each}
    {#if keys.some((k) => photos(k).length > 1)}
      <div class="row last">
        <label>{tr('Change picture')} <select value={set.minutes} onchange={(e) => { set.minutes = +e.currentTarget.value; save() }}>
          {#each every as [n, name] (n)}<option value={n}>{name}</option>{/each}
          {#if !every.some(([n]) => n === set.minutes)}<option value={set.minutes}>{tr('every')} {set.minutes} {tr('minutes')}</option>{/if}
        </select></label>
        <label class="check"><input type="checkbox" bind:checked={set.shuffle} onchange={save} /> {tr('In random order')}</label>
        <span class="grow"></span>
        {#if active}<button onclick={next}>{tr('Next pictures#button')}</button>{/if}
      </div>
    {/if}
  </article>
{:else}<p>{tr('No groups yet. Create one and choose a picture or a folder.')}</p>{/if}
<p>{tr('To change them from the phone add the “Change wallpapers” button to a page.')}</p>

{#snippet screen(id: string, from: string, name: string, r: Place, file?: string)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class={['screen', { on: !set.span && from === key }]} style={css(r)} onpointerdown={(e) => { e.stopPropagation(); down(e, id) }}>
    {#if file}<img src={link(file)} alt="" draggable="false" style={css(whole(from, file), r.x, r.y)} />{/if}
    <span>{name}</span>
  </div>
{/snippet}

<style>
  article { background: var(--s1); border-radius: var(--r); padding: 16px; display: grid; gap: 10px; }
  .tabs { display: flex; flex-wrap: wrap; gap: 6px; }
  .tabs button { background: none; color: var(--dim); display: flex; align-items: center; gap: 8px; }
  .tabs [aria-pressed='true'] { background: var(--s2); color: var(--tx); }
  .tabs i { font-size: 12px; color: var(--gold); }
  .head { width: 100%; max-width: var(--wide); }
  .choice[aria-pressed='true'] { color: var(--gold); }
  .stage { position: relative; overflow: hidden; border-radius: 7px; background: var(--bg); touch-action: none; }
  .stage.full { cursor: grab; }
  .stage.full:active { cursor: grabbing; }
  .stage img { position: absolute; max-width: none; pointer-events: none; }
  .out { opacity: 0.28; }
  .screen { position: absolute; overflow: hidden; border-radius: 3px; background: var(--s3); outline: 2px solid var(--dim); }
  .screen.on { outline-color: var(--gold); z-index: 1; }
  .screen span { position: absolute; left: 6px; bottom: 6px; padding: 2px 7px; border-radius: 5px; background: color-mix(in srgb, var(--bg) 80%, transparent); font-size: 12px; }
  .size { margin-left: auto; display: flex; align-items: center; gap: 8px; color: var(--dim); }
  .value { width: 42px; text-align: right; font-variant-numeric: tabular-nums; }
  .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sources .name { width: 170px; text-align: left; padding: 0 8px; }
  .sources .name.on { color: var(--gold); }
  .first { border-bottom: 1px solid var(--s2); padding-bottom: 10px; }
  .last { border-top: 1px solid var(--s2); padding-top: 10px; gap: 16px; }
  .last label:not(.check) { color: var(--dim); }
</style>
