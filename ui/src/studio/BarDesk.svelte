<script lang="ts">
  // The screens as they are on the desk: the bar is dragged onto the edge where it goes.
  import { tr } from '../tr'
  import type { Edge } from '../bar/host.svelte'
  import { around, type Place } from './monitors.svelte'

  interface Screen { id: string; title: string; primary: boolean; place: Place }
  interface Props { screens: Screen[]; where: Record<string, Edge>; onchange: (where: Record<string, Edge>) => void }
  const { screens, where, onchange }: Props = $props()

  const names: Record<Edge, string> = { top: tr('Top'), bottom: tr('Bottom'), left: tr('Left'), right: tr('Right') }
  const box = $derived(around(screens.map((s) => s.place)))
  const pct = ({ place: p }: Screen) => `left:${((p.x - box.x) / box.w) * 100}%;top:${((p.y - box.y) / box.h) * 100}%;width:${(p.w / box.w) * 100}%;height:${(p.h / box.h) * 100}%`
  let desk = $state<HTMLElement>()
  /** The screen the bar was taken from, and how things would be if it were left here. */
  let held = $state.raw<{ from: string; next: Record<string, Edge>; gone: boolean } | null>(null)
  const now = $derived(held?.next ?? where)

  function placed(from: string, to: string, edge: Edge) {
    const next = { ...where }
    delete next[from]
    // Two bars trade their screens.
    if (to !== from && where[to]) next[from] = where[to]
    next[to] = edge
    return next
  }
  function without(id: string) {
    const next = { ...where }
    delete next[id]
    return next
  }
  const alone = $derived(Object.keys(where).length < 2)
  function move(e: PointerEvent) {
    if (!held || !desk) return
    const { clientX: x, clientY: y } = e
    const all = [...desk.querySelectorAll<HTMLElement>('[data-screen]')].map((el) => {
      const r = el.getBoundingClientRect()
      return { id: el.dataset.screen!, r, far: Math.hypot(Math.max(r.left - x, 0, x - r.right), Math.max(r.top - y, 0, y - r.bottom)) }
    })
    const { id, r, far } = all.reduce((a, b) => (b.far < a.far ? b : a))
    const { from } = held
    if (far > 36) return void (held = { from, next: alone ? where : without(from), gone: !alone })
    const to: [number, Edge][] = [[Math.abs(y - r.top), 'top'], [Math.abs(r.bottom - y), 'bottom'], [Math.abs(x - r.left), 'left'], [Math.abs(r.right - x), 'right']]
    held = { from, next: placed(from, id, to.reduce((a, b) => (b[0] < a[0] ? b : a))[1]), gone: false }
  }
  function drop() {
    const next = held?.next
    held = null
    if (next && JSON.stringify(next) !== JSON.stringify(where)) onchange(next)
  }
  function keys(e: KeyboardEvent, id: string) {
    if (e.key === 'Delete' && !alone) return onchange(without(id))
    const edge = ({ ArrowUp: 'top', ArrowDown: 'bottom', ArrowLeft: 'left', ArrowRight: 'right' } as Record<string, Edge>)[e.key]
    if (!edge) return
    e.preventDefault()
    if (where[id] !== edge) onchange({ ...where, [id]: edge })
  }
</script>

<svelte:window onpointermove={move} onpointerup={drop} onpointercancel={() => (held = null)} />
<div class={['desk', { busy: held }]} bind:this={desk} style:aspect-ratio="{box.w} / {box.h}" style:width="min(100%, 640px, {Math.round((190 * box.w) / box.h)}px)">
  {#each screens as s (s.id)}
    {const edge = $derived(now[s.id])}
    <div class="screen" data-screen={s.id} style={pct(s)}>
      <span>{s.title}{#if s.primary}<small>{tr('Main screen')}</small>{/if}</span>
      {#if edge}
        <button class={['strip', edge]} onpointerdown={(e) => { if (e.button) return; e.preventDefault(); e.currentTarget.focus(); held = { from: s.id, next: where, gone: false } }} onkeydown={(e) => keys(e, s.id)} aria-label={tr('Bar on {0}: {1}. The arrows move it.', s.title, names[edge])} title={tr('Drag it onto another edge or screen')}><i></i></button>
        {#if !alone && !held}<button class="off" onclick={() => onchange(without(s.id))} aria-label={tr('Remove the bar from {0}', s.title)}><i class="fa-solid fa-xmark"></i></button>{/if}
      {:else if !held}
        <button class="more" onclick={() => onchange({ ...where, [s.id]: 'top' })} aria-label={tr('Add a bar on {0}', s.title)}><i class="fa-solid fa-plus"></i> {tr('Bar')}</button>
      {/if}
    </div>
  {/each}
</div>
<p class="hint">{held?.gone ? tr('Let go to take it off this screen.') : screens.length > 1 ? tr('Drag the bar onto the edge you want, also of another screen.') : tr('Drag the bar onto the edge you want.')}</p>

<style>
  .desk { position: relative; margin: 6px auto 0; user-select: none; }
  .screen { position: absolute; display: grid; place-items: center; border: 2px solid var(--bg); border-radius: 8px; background: var(--s3); overflow: hidden; }
  .screen > span { grid-area: 1 / 1; display: grid; justify-items: center; max-width: 100%; font-size: 13px; font-weight: 600; text-align: center; }
  .screen small { color: var(--dim); font-size: 12px; font-weight: 400; }
  .strip { position: absolute; height: auto; padding: 0; background: none; cursor: grab; touch-action: none; }
  .strip:hover { background: none; }
  .busy, .busy .strip { cursor: grabbing; }
  .strip i { position: absolute; border-radius: 3px; background: var(--gold); }
  .strip:hover i, .busy .strip i { box-shadow: 0 0 0 2px color-mix(in srgb, var(--gold) 35%, transparent); }
  .strip:focus-visible { outline: none; }
  .strip:focus-visible i { outline: 2px solid var(--blue); outline-offset: 1px; }
  .top { inset: 0 0 auto; height: 22px; }
  .top i { inset: 3px 3px auto; height: 9px; }
  .bottom { inset: auto 0 0; height: 22px; }
  .bottom i { inset: auto 3px 3px; height: 9px; }
  .left { inset: 0 auto 0 0; width: 22px; }
  .left i { inset: 3px auto 3px 3px; width: 9px; }
  .right { inset: 0 0 0 auto; width: 22px; }
  .right i { inset: 3px 3px 3px auto; width: 9px; }
  .more, .off { position: absolute; bottom: 14px; height: 24px; padding: 0 8px; font-size: 12px; opacity: 0; }
  .off { width: 24px; padding: 0; }
  .screen:hover .more, .screen:hover .off, .more:focus-visible, .off:focus-visible { opacity: 1; }
  .hint { margin: 8px 0 10px; text-align: center; font-size: 13px; color: var(--dim); }
</style>
