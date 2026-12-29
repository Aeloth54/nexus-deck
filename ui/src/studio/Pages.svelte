<script lang="ts">
  import { tr } from '../tr'
  import { toast } from '../link.svelte'
  import Icon from '../Icon.svelte'
  import { backdrop } from '../backdrop'
  import Tiles from '../Tiles.svelte'
  import BoardPicker from './BoardPicker.svelte'
  import { library, type Kind } from './catalog'
  import Inspector from './Inspector.svelte'
  import { tick } from 'svelte'
  import { openMenu } from './context.svelte'
  import { chosen, count, folder, moveBy, paste as pasteAll, shift as shiftBy } from './several.svelte'
  import { start } from './trial.svelte'
  import { add, commit, copyPage, dropPage, free, freeName, go, grid, remove, pageNames, studio, type Btn } from './store.svelte'

  // Like the phone's screen: 806 × 360 points, minus the bar.
  const W = 806
  const H = 320
  let room = $state(806)
  let tall = $state(360)
  // All of it fits: dragging an item there needs no scrolling.
  const zoom = $derived(Math.min(1.6, Math.max(0.35, Math.min((room - 40) / W, (tall - 16) / H))))

  const fitsHere = (k: { id: string }) => studio.folder === null || k.id !== 'folder'
  let seek = $state('')
  const sought = $derived(seek.trim().toLowerCase())
  const shelves = [...library.map((s) => s.title), 'Home Assistant']
  let shelf = $state(shelves[0])

  const names = $derived(pageNames())
  const view = $derived(studio.views.find((p) => p.name === studio.page))
  const shown = $derived(studio.folder === null ? view : view?.items.find((x) => x.i === studio.folder)?.folder)
  const g = $derived(grid())
  let spot = $state<{ x: number; y: number } | null>(null)

  // Moving and resizing: during the gesture only an outline moves.
  let ghost = $state<{ x: number; y: number; w: number; h: number; ok: boolean } | null>(null)
  let gesture: { i: number; resize: boolean; dx: number; dy: number; x: number; y: number } | null = null
  /** Several items dragged together. */
  let ghosts = $state<{ moved: { x: number; y: number; w: number; h: number }[]; dx: number; dy: number; ok: boolean } | null>(null)
  /** The box that selects, in cells with decimals. */
  let band = $state<{ x: number; y: number; w: number; h: number } | null>(null)
  let sweep: { x: number; y: number; px: number; py: number; base: number[] } | null = null
  let copied = $state<string | null>(null)
  let board = $state<HTMLElement>()

  function point(e: MouseEvent) {
    const r = board!.getBoundingClientRect()
    return { x: ((e.clientX - r.left) / r.width) * g!.cols, y: ((e.clientY - r.top) / r.height) * g!.rows }
  }
  function cell(e: MouseEvent) {
    const p = point(e)
    return { x: Math.floor(p.x), y: Math.floor(p.y) }
  }
  function toggle(i: number) {
    studio.picked = studio.picked.includes(i) ? studio.picked.filter((n) => n !== i) : [...studio.picked, i]
  }
  function down(e: PointerEvent, i: number, resize = false) {
    if (e.button) return
    e.stopPropagation()
    spot = null
    if (e.ctrlKey || e.shiftKey) return toggle(i)
    if (!studio.picked.includes(i)) studio.selected = i
    const b = g!.buttons[i]!
    const at = cell(e)
    gesture = { i, resize, dx: at.x - b.x, dy: at.y - b.y, x: e.clientX, y: e.clientY }
  }
  function move(e: PointerEvent) {
    if (sweep) return drawBand(e)
    if (!gesture || (!ghost && !ghosts && Math.hypot(e.clientX - gesture.x, e.clientY - gesture.y) < 5)) return
    const b = g!.buttons[gesture.i]!
    const at = cell(e)
    if (studio.picked.length > 1) {
      ghosts = shiftBy(at.x - gesture.dx - b.x, at.y - gesture.dy - b.y)
      return
    }
    const next = gesture.resize
      ? { x: b.x, y: b.y, w: Math.min(g!.cols, Math.max(at.x + 1, b.x + 1)) - b.x, h: Math.min(g!.rows, Math.max(at.y + 1, b.y + 1)) - b.y }
      : { x: clamp(at.x - gesture.dx, g!.cols - (b.w || 1)), y: clamp(at.y - gesture.dy, g!.rows - (b.h || 1)), w: b.w || 1, h: b.h || 1 }
    ghost = { ...next, ok: free(next.x, next.y, next.w, next.h, gesture.i) || !!swap(gesture.i, next) }
  }
  const clamp = (v: number, max: number) => Math.min(max, Math.max(0, v))
  /** Over an item of the same size the two swap places. */
  function swap(i: number, to: { x: number; y: number; w: number; h: number }) {
    return g!.buttons.find((b, n) => b && n !== i && b.x === to.x && b.y === to.y && (b.w || 1) === to.w && (b.h || 1) === to.h)
  }
  function drawBand(e: PointerEvent) {
    if (!band && Math.hypot(e.clientX - sweep!.px, e.clientY - sweep!.py) < 5) return
    const p = point(e)
    const [x, y] = [clamp(p.x, g!.cols), clamp(p.y, g!.rows)]
    band = { x: Math.min(x, sweep!.x), y: Math.min(y, sweep!.y), w: Math.abs(x - sweep!.x), h: Math.abs(y - sweep!.y) }
    spot = null
    const inside = g!.buttons.flatMap((b, i) => (b && b.x < band!.x + band!.w && band!.x < b.x + (b.w || 1) && b.y < band!.y + band!.h && band!.y < b.y + (b.h || 1) ? [i] : []))
    studio.picked = [...new Set([...sweep!.base, ...inside])]
  }
  function up() {
    if (sweep) {
      sweep = band = null
      return
    }
    if (gesture && ghosts) moveBy(ghosts.dx, ghosts.dy)
    // A click without dragging, on one of the group, leaves only that one.
    else if (gesture && !ghost && studio.picked.length > 1) studio.selected = gesture.i
    ghosts = null
    if (gesture && ghost?.ok) {
      const b = g!.buttons[gesture.i]!
      const { x, y, w, h } = ghost
      const other = gesture.resize ? undefined : swap(gesture.i, ghost)
      if (other) Object.assign(other, { x: b.x, y: b.y })
      Object.assign(b, { x, y, w, h })
      commit()
    }
    gesture = null
    ghost = null
  }
  function empty(e: MouseEvent) {
    if (e.button && e.type !== 'contextmenu') return
    const more = e.type !== 'contextmenu' && (e.ctrlKey || e.shiftKey)
    if (!more) {
      studio.selected = null
      spot = cell(e)
    }
    if (e.type !== 'contextmenu') sweep = { ...point(e), px: e.clientX, py: e.clientY, base: [...studio.picked] }
  }
  function drop(e: DragEvent) {
    e.preventDefault()
    const kind = library.flatMap((s) => s.kinds).find((k) => k.id === e.dataTransfer?.getData('text/plain'))
    if (kind) add(kind.make, cell(e))
  }
  function open(i: number) {
    if (g?.buttons[i]?.elementType !== 'folder' || studio.folder !== null) return
    studio.folder = i
    studio.selected = null
  }

  function key(e: KeyboardEvent) {
    const writing = (e.target as Element).closest('input, textarea, select, dialog')
    if (writing || document.querySelector('dialog[open]')) return
    const some = studio.picked.length > 0
    // With Caps Lock on they are capitals.
    const letter = e.key.toLowerCase()
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]
    if (e.key === 'Delete' && some) remove()
    else if (e.key === 'Escape') some ? (studio.selected = null) : (studio.folder = null)
    else if (e.key === 'F2') some ? pen('#name') : renamePage(studio.page)
    else if (e.ctrlKey && letter === 'a' && g) studio.picked = g.buttons.flatMap((b, i) => (b ? [i] : []))
    else if (e.ctrlKey && letter === 'c' && some) copy()
    else if (e.ctrlKey && letter === 'v' && copied) paste(copied)
    else if (e.ctrlKey && letter === 'd' && some) paste(JSON.stringify(chosen()))
    else if (step && some) moveBy(step[0], step[1])
    else return
    e.preventDefault()
  }
  const pen = (field: string) => document.querySelector<HTMLInputElement>(field)?.select()
  async function renamePage(name: string) {
    go(name)
    await tick()
    pen('#pname')
  }
  /** In the chosen cell, which is then no longer needed. */
  function put(make: Partial<Btn>) {
    add(make, spot ?? undefined)
    spot = null
  }
  const copy = () => (copied = JSON.stringify(chosen()))
  function paste(text: string) {
    const group = JSON.parse(text) as Btn[]
    if (group.length > 1) {
      pasteAll(group, spot ?? undefined)
      spot = null
      return
    }
    const b = group[0]
    // The state of a two-action button must not be shared with its copy.
    if (b.altId) b.altId = crypto.randomUUID()
    if (b.folder && studio.folder !== null) return toast(tr('A folder can’t be inside another folder'))
    put(b)
  }

  function tileMenu(e: MouseEvent, i: number) {
    spot = null
    if (studio.picked.length > 1 && studio.picked.includes(i)) {
      const n = studio.picked.length
      return openMenu(e, [
        { icon: 'fa-solid fa-copy', name: tr('Copy'), keys: 'Ctrl+C', run: copy },
        { icon: 'fa-solid fa-clone', name: tr('Duplicate'), keys: 'Ctrl+D', run: () => paste(JSON.stringify(chosen())) },
        { icon: 'fa-solid fa-folder', name: tr('Put in a folder'), off: studio.folder !== null || chosen().some((b) => b.folder), run: folder },
        null,
        { icon: 'fa-solid fa-trash', name: tr('Delete {0}', count(n)), keys: tr('Del'), bad: true, run: () => remove() },
      ])
    }
    studio.selected = i
    const b = g!.buttons[i]!
    openMenu(e, [
      ...(['button', 'audio_output', 'wallpaper'].includes(b.elementType) ? [{ icon: 'fa-solid fa-play', name: tr('Test'), run: () => start('tap') }, null] : []),
      ...(b.elementType === 'folder' && studio.folder === null
        ? [{ icon: 'fa-solid fa-folder-open', name: tr('Open the folder'), keys: tr('Double click'), run: () => open(i) }, null]
        : []),
      { icon: 'fa-solid fa-copy', name: tr('Copy'), keys: 'Ctrl+C', run: copy },
      { icon: 'fa-solid fa-clone', name: tr('Duplicate'), keys: 'Ctrl+D', run: () => paste(JSON.stringify([b])) },
      null,
      { icon: 'fa-solid fa-trash', name: tr('Delete'), keys: tr('Del'), bad: true, run: () => remove() },
    ])
  }
  function emptyMenu(e: MouseEvent) {
    empty(e)
    openMenu(e, [
      { icon: 'fa-solid fa-paste', name: tr('Paste here'), keys: 'Ctrl+V', off: !copied, run: () => copied && paste(copied) },
      { icon: 'fa-solid fa-house-signal', name: tr('From Home Assistant…'), run: () => (boards = true) },
      null,
      ...library[0].kinds
        .filter((k) => ['app', 'url', 'home_assistant'].includes(k.id) || (k.id === 'folder' && studio.folder === null))
        .map((k) => ({ icon: k.icon, name: k.name, run: () => put(k.make) })),
    ])
  }
  function pageMenu(e: MouseEvent, name: string, n: number) {
    const page = studio.config!.pages[name]
    const first = studio.config!.active_page === name
    openMenu(e, [
      {
        icon: 'fa-solid fa-pen', name: tr('Rename'), keys: 'F2', run: () => renamePage(name),
      },
      { icon: 'fa-solid fa-clone', name: tr('Duplicate'), run: () => copyPage(name) },
      { icon: 'fa-solid fa-flag', name: first ? tr('Already opens first') : tr('Open first'), off: first, run: () => { studio.config!.active_page = name; commit() } },
      { icon: page.isHidden ? 'fa-solid fa-eye' : 'fa-solid fa-eye-slash', name: page.isHidden ? tr('Show') : tr('Hide'), run: () => { page.isHidden = !page.isHidden; commit() } },
      null,
      { icon: 'fa-solid fa-chevron-left', name: tr('Move left'), off: !n, run: () => shift(name, -1) },
      { icon: 'fa-solid fa-chevron-right', name: tr('Move right'), off: n === names.length - 1, run: () => shift(name, 1) },
      null,
      { icon: 'fa-solid fa-trash', name: tr('Delete'), bad: true, run: () => dropPage(name) },
    ])
  }

  function newPage() {
    const name = freeName(tr('New'))
    studio.config!.pages[name] = { rows: 4, cols: 6, isHidden: false, buttons: [] }
    commit()
    go(name)
  }
  let boards = $state(false)
  /** A page with all the pieces of a group, as big as needed. */
  function fill(name: string, pieces: Partial<Btn>[]) {
    const cells = pieces.reduce((n, p) => n + (p.w ?? 1), 0)
    studio.config!.pages[name] = { rows: Math.max(3, Math.min(6, Math.ceil(cells / 6))), cols: 6, isHidden: false, buttons: [] }
    go(name)
    for (const p of pieces) add(p)
    studio.selected = null
  }
  function shift(name: string, by: number) {
    const all = pageNames()
    const from = all.indexOf(name)
    const to = from + by
    if (to < 0 || to >= all.length) return
    all.splice(to, 0, ...all.splice(from, 1))
    studio.config!.page_order = all
    commit()
  }
  // Pages are reordered by dragging them.
  let carried = $state<string | null>(null)
  let over = $state<number | null>(null)
  function release(e: DragEvent, n: number) {
    e.preventDefault()
    if (carried) shift(carried, n - names.indexOf(carried))
    carried = over = null
  }
  const place = (b: Btn) => `grid-area: ${b.y + 1} / ${b.x + 1} / span ${b.h || 1} / span ${b.w || 1}`
</script>

<svelte:window onkeydown={key} onpointermove={move} onpointerup={up} />

<div class="editor">
  <div class="desk">
    <ul>
      {#each names as name, n (name)}
        <li>
          <button
            class={{ before: over === n && carried && names.indexOf(carried) > n, after: over === n && carried && names.indexOf(carried) < n }}
            aria-current={name === studio.page ? 'page' : undefined} onclick={() => go(name)} oncontextmenu={(e) => pageMenu(e, name, n)}
            draggable="true" ondragstart={(e) => { carried = name; e.dataTransfer!.effectAllowed = 'move' }} ondragend={() => (carried = over = null)}
            ondragover={(e) => { if (carried) { e.preventDefault(); over = n } }} ondragleave={() => (over = null)} ondrop={(e) => release(e, n)}
          >
            <span>{name}</span>{#if studio.config?.pages[name].isHidden}<i class="fa-solid fa-eye-slash" title={tr('Hidden#page')}></i>{/if}
          </button>
        </li>
      {/each}
      <li><button class="new" onclick={newPage} aria-label={tr('New page')} title={tr('New page')}><i class="fa-solid fa-plus"></i></button></li>
    </ul>
    {#if studio.folder !== null}
      <div class="row crumbs">
        <button class="quiet" onclick={() => (studio.folder = studio.selected = null)}><i class="fa-solid fa-chevron-left"></i> {studio.page}</button>
        <h2>{studio.config?.pages[studio.page].buttons[studio.folder]?.name || tr('Folder')}</h2>
      </div>
    {/if}
    <div class="stage" bind:clientWidth={room} bind:clientHeight={tall}>
    {#if shown && g}
      <div class="fit" style:width="{W * zoom}px" style:height="{H * zoom}px">
        <!-- The same tiles as the phone, with real values; the grid on top takes the taps. -->
        <div class="phone" style:--vw="{W}px" style:--vh="{H + 40}px" style:width="{W}px" style:height="{H}px" style:transform="scale({zoom})">
          <div class="look deck" style:--cols={g.cols} style:--rows={g.rows} style={studio.folder === null && view ? backdrop(view) : ''} inert><Tiles grid={shown} page={studio.page} folder={studio.folder ?? undefined} /></div>
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="board" bind:this={board} style:--cols={g.cols} style:--rows={g.rows} onpointerdown={empty} oncontextmenu={emptyMenu} ondragover={(e) => e.preventDefault()} ondrop={drop}>
            {#if spot}<span class="spot" style="grid-area: {spot.y + 1} / {spot.x + 1}"><i class="fa-solid fa-plus"></i></span>{/if}
            {#each g.buttons as b, i (i)}
              {#if b}
                <button
                  class={['item', { on: studio.picked.includes(i) }]} style={place(b)}
                  onpointerdown={(e) => down(e, i)} onfocus={(e) => e.currentTarget.matches(':focus-visible') && !studio.picked.includes(i) && (studio.selected = i)} ondblclick={() => open(i)} oncontextmenu={(e) => tileMenu(e, i)} aria-label={b.name || b.elementType}
                >
                  {#if studio.selected === i}<span class="corner" onpointerdown={(e) => down(e, i, true)}></span>{/if}
                </button>
              {/if}
            {/each}
            {#each ghosts?.moved ?? [] as m, n (n)}<span class={['ghost', { ok: ghosts?.ok }]} style="grid-area: {m.y + 1} / {m.x + 1} / span {m.h} / span {m.w}"></span>{/each}
            {#if band}<span class="band" style="left: {(band.x / g.cols) * 100}%; top: {(band.y / g.rows) * 100}%; width: {(band.w / g.cols) * 100}%; height: {(band.h / g.rows) * 100}%"></span>{/if}
            {#if ghost}<span class={['ghost', { ok: ghost.ok }]} style="grid-area: {ghost.y + 1} / {ghost.x + 1} / span {ghost.h} / span {ghost.w}"></span>{/if}
          </div>
        </div>
      </div>
    {/if}
    </div>
    <p class="help">
      {#if spot}{tr('Cell selected: press an item below to put it there.')}
      {:else}{tr('Drag to move, pull the corner to resize. Drag on the empty space, or Ctrl+click, to select several.')}{/if}
    </p>

    <div class="shelf">
      <div class="tabs">
        {#each shelves as title (title)}<button aria-pressed={!sought && shelf === title} onclick={() => ((shelf = title), (seek = ''))}>{title}</button>{/each}
        <input class="seek" type="search" bind:value={seek} placeholder={tr('Search')} aria-label={tr('Search the items to add')} />
      </div>
      <!-- One on top of the other: the height doesn't change going from one to the next, and the grid stands still. -->
      <div class="stack">
        {#each library as section (section.title)}
          <div class={['library', { shut: sought || shelf !== section.title }]}>
            {#each section.groups as group (group.title)}
            <div class="kinds" role="group" aria-label={group.title}>
            <small>{group.title}</small>
            {#each group.kinds.filter(fitsHere) as kind (kind.id)}{@render piece(kind)}{/each}
            </div>
            {/each}
          </div>
        {/each}
        <div class={['library', { shut: !sought }]}>
          {#if sought}
            <div class="kinds" role="group" aria-label={tr('Found')}>
              <small>{tr('Found')}</small>
              {#each [...new Set(library.flatMap((s) => s.kinds.filter((k) => fitsHere(k) && `${k.name} ${s.title}`.toLowerCase().includes(sought))))] as kind (kind.id)}{@render piece(kind)}{:else}<small>{tr('Nothing with this name.')}</small>{/each}
            </div>
          {/if}
        </div>
        <div class={['library', { shut: sought || shelf !== 'Home Assistant' }]}>
          <button class="from" onclick={() => (boards = true)}><i class="fa-solid fa-house-signal"></i><span>{tr('Choose from the dashboards…')}</span></button>
        </div>
      </div>
    </div>
  </div>

  <aside class="right"><Inspector onopen={open} /></aside>
</div>

{#snippet piece(kind: Kind)}
              <button draggable="true" ondragstart={(e) => e.dataTransfer?.setData('text/plain', kind.id)} onclick={() => put(kind.make)}
                oncontextmenu={(e) => openMenu(e, [{ icon: 'fa-solid fa-plus', name: spot ? tr('Put in the selected cell') : tr('Add to the page'), run: () => put(kind.make) }])}>
                <span class="icon"><Icon icon={kind.icon} /></span><span>{kind.name}</span>
              </button>
{/snippet}

{#if boards}<BoardPicker onpick={put} onpage={fill} onclose={() => (boards = false)} />{/if}

<style>
  .seek { width: 130px; height: 30px; margin-left: auto; padding: 0 10px; font-size: 13px; }
  .editor { height: 100%; display: grid; grid-template-columns: minmax(0, 1fr) 300px; }
  .right { overflow-y: auto; padding: 16px; display: flex; flex-direction: column; gap: 10px; border-left: 1px solid var(--s2); }
  .desk { min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  ul { list-style: none; padding: 12px 20px 0; display: flex; flex-wrap: wrap; gap: 4px; }
  li { min-width: 0; }
  li button { max-width: 220px; display: flex; align-items: center; gap: 8px; background: none; color: var(--dim); font-weight: 500; }
  li [aria-current] { background: var(--s2); color: var(--gold); }
  li span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  li i { font-size: 11px; color: var(--dim); }
  li .before { box-shadow: -3px 0 0 var(--gold); }
  li .after { box-shadow: 3px 0 0 var(--gold); }
  .new { width: 34px; padding: 0; justify-content: center; }
  .crumbs { padding: 8px 20px 0; }
  .stage { flex: 1; min-height: 0; padding: 12px 20px 4px; overflow: hidden; display: grid; place-content: center; }
  .help { padding: 4px 20px 10px; }
  .shelf { flex: none; border-top: 1px solid var(--s2); padding: 10px 20px 14px; display: grid; gap: 8px; }
  .tabs { display: flex; gap: 4px; }
  .tabs button { background: none; color: var(--dim); font-weight: 500; }
  .tabs [aria-pressed='true'] { background: var(--s2); color: var(--gold); }
  .stack { display: grid; max-height: 32vh; overflow-y: auto; }
  .library { grid-area: 1 / 1; display: grid; grid-template-columns: repeat(auto-fill, minmax(148px, 1fr)); gap: 6px 14px; align-content: start; }
  .kinds { display: grid; gap: 6px; align-content: start; min-width: 0; }
  .kinds small { color: var(--dim); font-size: 12px; }
  .shut { visibility: hidden; }
  .library button { background: var(--s1); text-align: left; display: flex; align-items: center; gap: 10px; cursor: grab; }
  .library button:hover { background: var(--s2); }
  .library .from { grid-column: span 2; justify-self: start; cursor: pointer; }
  .library .icon { width: 18px; display: grid; place-items: center; color: var(--blue); flex: none; }
  .library span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .phone { position: relative; transform-origin: 0 0; }
  .look { position: absolute; inset: 0; background: var(--bg) center / cover; border-radius: 12px; padding-top: 9px; isolation: isolate; }
  /* The cells, behind the tiles. */
  .look::before {
    content: ''; position: absolute; inset: 9px 10px; z-index: -1;
    background:
      linear-gradient(to right, var(--s2) 1px, transparent 1px) 0 0 / calc((100% + var(--gap)) / var(--cols)) 100%,
      linear-gradient(to bottom, var(--s2) 1px, transparent 1px) 0 0 / 100% calc((100% + var(--gap)) / var(--rows));
  }
  .board {
    position: absolute; inset: 9px 10px 9px; display: grid; gap: var(--gap);
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr)); grid-template-rows: repeat(var(--rows), minmax(0, 1fr));
  }
  .item { position: relative; padding: 0; height: auto; background: none; border-radius: var(--r); cursor: grab; touch-action: none; }
  .board .item.item:hover { background: color-mix(in srgb, var(--tx) 5%, transparent); }
  .item.on { outline: 2px solid var(--gold); }
  .corner { position: absolute; right: -5px; bottom: -5px; width: 16px; height: 16px; border-radius: 5px; background: var(--gold); cursor: nwse-resize; }
  .band { position: absolute; border: 1px solid var(--gold); background: color-mix(in srgb, var(--gold) 12%, transparent); border-radius: 4px; pointer-events: none; z-index: 2; }
  .ghost { border-radius: var(--r); background: color-mix(in srgb, var(--bad) 30%, transparent); pointer-events: none; }
  .ghost.ok { background: color-mix(in srgb, var(--blue) 30%, transparent); }
  .spot { border-radius: var(--r); border: 2px dashed var(--gold); display: grid; place-items: center; color: var(--gold); pointer-events: none; }
</style>
