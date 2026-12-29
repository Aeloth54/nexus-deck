<!-- The widgets of one screen, between the wallpaper and the icons. -->
<script lang="ts">
  import { connect, pc } from './link.svelte'
  import { forWidgets } from './theme.svelte'
  import { tr } from './tr'
  import { api } from './studio/store.svelte'
  import { dress, ground, lift, shape, start, waves } from './widgets/ground.svelte'
  import { fitting, full, tinted } from './widgets/look'
  import Widget from './widgets/Widget.svelte'
  import { align, boxOf, grown, partOf, SIZES, twin, type Guide, type Widget as Item } from './widgets/widgets'

  start()
  connect(true)
  let size = $state({ w: innerWidth, h: innerHeight })
  const spots = $derived(ground.widgets.map((w): [number, number, number, number] => [w.x * size.w, w.y * size.h, w.w * size.w, w.h * size.h]))

  // --- The menu of a widget, and moving them right here
  let menu = $state<{ id: string; x: number; y: number; sure: boolean; why: string } | null>(null)
  let paper = $state({ w: 0, h: 0 })
  const chosen = $derived(ground.widgets.find((w) => w.id === menu?.id))
  const corner = $derived(menu && { x: Math.max(6, Math.min(menu.x, size.w - paper.w - 6)), y: Math.max(6, Math.min(menu.y, size.h - paper.h - 6)) })
  let moving = $state(false)
  $effect(() => {
    if (moving) shape([[0, 0, size.w, size.h]])
    else shape(corner && chosen ? [...spots, [corner.x, corner.y, paper.w, paper.h]] : spots)
  })
  const under = (x: number, y: number) => document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-id]')?.dataset.id
  function ask(x: number, y: number) {
    const id = moving ? undefined : under(x, y)
    menu = id ? { id, x, y, sure: false, why: '' } : null
  }
  function done() {
    menu = held = null
    guides = []
    moving = false
  }
  /** The others may have changed from the Studio since: only this one is written over. */
  async function change(work: (all: Item[]) => Item[]) {
    try {
      const { widgets } = await api<{ widgets: Item[] }>('widgets')
      await api('widgets', 'PUT', work(widgets))
      return true
    } catch (e) {
      if (menu) menu.why = (e as Error).message
      return false
    }
  }
  const put = (now: Item) => change((all) => all.map((w) => (w.id === now.id ? { ...w, x: now.x, y: now.y, w: now.w, h: now.h } : w)))
  const grow = (w: Item, by: number) => put({ ...w, ...partOf(grown(boxOf(w, size), by, size, SIZES[w.kind].least), size) })
  const copy = async (w: Item) => (await change((all) => [...all, twin(all.find((o) => o.id === w.id) ?? w, crypto.randomUUID(), all, size)])) && (menu = null)
  async function remove(w: Item) {
    if (!menu!.sure) menu!.sure = true
    else if (await change((all) => all.filter((o) => o.id !== w.id))) menu = null
  }
  let held = $state.raw<{ id: string; x: number; y: number; far: boolean; from: Item } | null>(null)
  let guides = $state.raw<Guide[]>([])
  function down(e: PointerEvent, w: Item, far: boolean) {
    if (e.button) return
    e.stopPropagation()
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    held = { id: w.id, x: e.clientX, y: e.clientY, far, from: $state.snapshot(w) as Item }
  }
  function drag(e: PointerEvent) {
    const w = held && ground.widgets.find((w) => w.id === held!.id)
    if (!w || !held) return
    const others = ground.widgets.filter((o) => o.id !== w.id).map((o) => boxOf(o, size))
    // Alt leaves it free.
    const found = align(boxOf(held.from, size), e.clientX - held.x, e.clientY - held.y, others, size, e.altKey ? 0 : 8, held.far ? SIZES[w.kind].least : undefined)
    guides = found.guides
    Object.assign(w, partOf(found.box, size))
  }
  function drop() {
    const w = held && ground.widgets.find((w) => w.id === held!.id)
    held = null
    guides = []
    if (w) put($state.snapshot(w) as Item)
  }
  const places: Record<string, HTMLElement> = $state({})
  const over = (a: Item, b: Item) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
  /** What Nexus needs to draw a wave by itself, in pixels. */
  function wave(item: Item, index: number) {
    const canvas = places[item.id]?.querySelector('canvas')
    // Below another widget it stays in the page: the ones of Nexus are above everything.
    if ((item.kind !== 'sound' && item.kind !== 'voice') || !canvas || ground.widgets.slice(index + 1).some((other) => over(item, other))) return []
    const look = tinted(full(item, forWidgets()), pc.media)
    const px = (n: number) => Math.round(n * devicePixelRatio)
    const box = places[item.id].getBoundingClientRect(), inside = canvas.getBoundingClientRect()
    const [left, top] = [px(box.left + look.border), px(box.top + look.border)]
    const size = { w: canvas.clientWidth, h: canvas.clientHeight }
    return [{
      id: item.id, kind: item.kind, style: look.style, bars: fitting(item.kind, look, size),
      place: [left, top, px(box.right - look.border) - left, px(box.bottom - look.border) - top],
      wave: [px(inside.left) - left, px(inside.top) - top, px(inside.right) - px(inside.left), px(inside.bottom) - px(inside.top)],
      thick: look.thick, gain: look.gain, flip: look.flip, colors: [look.accent, look.second || look.accent], shadow: look.shadow,
      opacity: look.opacity, round: Math.max(0, look.round - look.border) * devicePixelRatio, scale: devicePixelRatio,
    }]
  }
  $effect(() => {
    void size
    // Those of Nexus would be above the menu.
    waves(moving || menu ? [] : ground.widgets.flatMap(wave))
  })
  /** A click on the desktop, where a widget is: the window came up to answer it. */
  function touch(x: number, y: number) {
    const there = document.elementFromPoint(x, y)
    if (there instanceof HTMLTextAreaElement) there.focus()
    else there?.closest('button')?.click()
  }
  Object.assign(window, { nexusTouch: touch, nexusMenu: ask })
  /** A note being written keeps its own menu: copy, paste. */
  function context(e: MouseEvent) {
    if (e.target instanceof HTMLTextAreaElement && e.target === document.activeElement) return
    e.preventDefault()
    if (moving || !under(e.clientX, e.clientY)) return
    lift()
    ask(e.clientX, e.clientY)
  }
</script>

<!-- With the icons hidden the clicks come straight here. -->
<svelte:window onclick={(e) => e.isTrusted && e.target instanceof HTMLTextAreaElement && lift()} oncontextmenu={context} onblur={done} onkeydown={(e) => (menu || moving) && ['Escape', 'Enter'].includes(e.key) && (moving || e.key === 'Escape') && done()} onpointerdown={(e) => menu && !(e.target as Element).closest('.menu') && (menu = null)} onresize={() => (size = { w: innerWidth, h: innerHeight })} />

{#each ground.widgets as widget (widget.id)}
  <div class="place" data-id={widget.id} bind:this={places[widget.id]} style:left="{widget.x * 100}%" style:top="{widget.y * 100}%" style:width="{widget.w * 100}%" style:height="{widget.h * 100}%"><Widget {widget} />
    {#if moving}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="cover" onpointerdown={(e) => down(e, widget, false)} onpointermove={drag} onpointerup={drop} onpointercancel={drop}><span onpointerdown={(e) => down(e, widget, true)}></span></div>
    {/if}
  </div>
{/each}
{#if moving}
  {#each guides as g (g.axis)}<span class={['guide', g.axis]} style:left="{g.axis === 'x' ? g.at : g.from}px" style:top="{g.axis === 'x' ? g.from : g.at}px" style:--long="{g.to - g.from}px"></span>{/each}
  <div class="tell"><span>{tr('Drag the widgets, or their corner. Alt places them freely.')}</span><button onclick={done}><i class="fa-solid fa-check"></i> {tr('Done')}</button></div>
{/if}
{#if menu && corner && chosen}
  <div class="menu" role="group" aria-label={tr('Widget')} bind:offsetWidth={paper.w} bind:offsetHeight={paper.h} style:left="{corner.x}px" style:top="{corner.y}px">
    <button onclick={() => (dress(chosen.id), done())}><i class="fa-solid fa-palette"></i>{tr('Change its look')}</button>
    <button onclick={() => ((menu = null), (moving = true))}><i class="fa-solid fa-up-down-left-right"></i>{tr('Move it here')}</button>
    <button onclick={() => grow(chosen, 1.15)}><i class="fa-solid fa-plus"></i>{tr('Bigger')}</button>
    <button onclick={() => grow(chosen, 1 / 1.15)}><i class="fa-solid fa-minus"></i>{tr('Smaller')}</button>
    <button onclick={() => copy(chosen)}><i class="fa-solid fa-clone"></i>{tr('Duplicate')}</button>
    <hr />
    <button class="bad" onclick={() => remove(chosen)}><i class="fa-solid fa-trash"></i>{menu.sure ? tr('Click again to remove it') : tr('Remove')}</button>
    {#if menu.why}<p role="alert">{menu.why}</p>{/if}
  </div>
{/if}
<div class="said" role="status">{pc.toast}</div>

<style>
  :global(html), :global(body) { background: transparent; }
  .place { position: fixed; }
  .cover { position: absolute; inset: 0; border-radius: 14px; box-shadow: 0 0 0 2px var(--gold); background: rgb(0 0 0 / 0.12); cursor: move; touch-action: none; }
  .cover span { position: absolute; right: -8px; bottom: -8px; width: 18px; height: 18px; border-radius: 50%; background: var(--gold); cursor: nwse-resize; }
  .guide { position: fixed; background: #ff4fa3; pointer-events: none; }
  .guide.x { width: 1.5px; height: var(--long); }
  .guide.y { height: 1.5px; width: var(--long); }
  .tell { position: fixed; left: 50%; bottom: 80px; transform: translateX(-50%); display: flex; align-items: center; gap: 16px; padding: 8px 8px 8px 18px; border-radius: 12px; background: var(--sheet); border: 1px solid var(--s3); }
  .tell button { height: 34px; padding: 0 16px; border-radius: 8px; background: var(--gold); color: var(--ink); font-weight: 600; }
  .menu { position: fixed; width: 220px; padding: 6px; border-radius: 12px; background: var(--sheet); border: 1px solid var(--s3); font-size: 13px; }
  .menu button { width: 100%; height: 34px; padding: 0 10px; display: flex; align-items: center; gap: 10px; border-radius: 7px; text-align: left; }
  .menu button:hover { background: var(--s3); }
  .menu i { width: 16px; text-align: center; color: var(--dim); }
  .menu .bad, .menu .bad i, .menu p { color: var(--bad); }
  .menu p { padding: 4px 10px 6px; }
  hr { height: 1px; margin: 5px 10px; border: 0; background: var(--s3); }
  /* There's no room for it, but it can be read aloud. */
  .said { position: fixed; width: 1px; height: 1px; overflow: hidden; opacity: 0; }
</style>
