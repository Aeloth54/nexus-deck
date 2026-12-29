<script lang="ts">
  // The panel for dragged windows as it is on each screen: here it's arranged, and new places are made.
  import { flip } from 'svelte/animate'
  import { tr } from '../tr'
  import type { Edge } from '../bar/host.svelte'
  import { around, type Place } from './monitors.svelte'
  import { cut, even, read, written, zones, type Column, type Snap, type Zone } from './places'

  interface Screen { id: string; title: string; primary: boolean; place: Place; wide: number; usual: string[] }
  interface Props { screens: Screen[]; where: Record<string, Edge>; ready: Snap[]; chosen: Record<string, string[]>; onchange: (chosen: Record<string, string[]>) => void }
  const { screens, where, ready, chosen, onchange }: Props = $props()

  /** What a screen can offer at most, as in the engine. */
  const MOST = 12
  const names: Record<string, string> = {
    full: tr('Whole screen'), halves: tr('Two halves'), left: tr('Large on the left'), right: tr('Large on the right'),
    thirds: tr('Three columns'), middle: tr('Large in the middle'), side: tr('Half and two quarters'), quarters: tr('Four quarters'),
    rows: tr('Two rows'), rows3: tr('Three rows'),
  }
  const name = (id: string) => names[id] ?? tr('Made by you')
  const parts = (id: string) => ready.find((l) => l.id === id)?.zones ?? zones(read(id))
  const at = ([x, y, w, h]: Zone) => `left:${x / 0.24}%;top:${y / 0.24}%;width:${w / 0.24}%;height:${h / 0.24}%`

  let picked = $state('')
  const screen = $derived(screens.find((s) => s.id === picked) ?? screens.find((s) => s.primary) ?? screens[0])
  const offered = (s: Screen) => chosen[s.id] ?? s.usual
  const box = $derived(around(screens.map((s) => s.place)))
  const pct = ({ place: p }: Screen) => `left:${((p.x - box.x) / box.w) * 100}%;top:${((p.y - box.y) / box.h) * 100}%;width:${(p.w / box.w) * 100}%;height:${(p.h / box.h) * 100}%`
  const save = (list: string[], on: Screen[] = [screen]) => onchange({ ...chosen, ...Object.fromEntries(on.map((s) => [s.id, list])) })

  // ---- Which ones, and in which order
  /** Its own copy while something moves. */
  let held = $state.raw<{ id: string; list: string[] } | null>(null)
  const list = $derived(held?.list ?? offered(screen))
  const rest = $derived([...new Set([...ready.map((l) => l.id), ...screens.flatMap(offered)])].filter((id) => !list.includes(id)))
  const full = $derived(list.length >= MOST)
  let panel = $state<HTMLElement>()
  let out = $state<HTMLElement>()
  /** The place under the mouse, shown as large as it will be. */
  let shown = $state.raw<Zone | null>(null)

  const inside = (el: Element, x: number, y: number) => { const r = el.getBoundingClientRect(); return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom }
  function down(e: PointerEvent, id: string) {
    if (e.button || (e.target as Element).closest('.x')) return
    e.preventDefault()
    ;(e.currentTarget as HTMLElement).focus()
    held = { id, list: [...offered(screen)] }
    shown = null
  }
  function move(e: PointerEvent) {
    if (line !== null) return slide(e)
    if (!held || !panel || !out) return
    const { clientX: x, clientY: y } = e
    const { id } = held
    const others = held.list.filter((o) => o !== id)
    if (inside(out, x, y)) {
      if (others.length !== held.list.length) held = { id, list: others }
    } else if (inside(panel, x, y) && others.length < MOST) {
      const before = [...panel.querySelectorAll<HTMLElement>('[data-id]')].filter((el) => {
        const r = el.getBoundingClientRect()
        return el.dataset.id !== id && (r.bottom < y || (r.top <= y && r.left + r.width / 2 < x))
      }).length
      if (held.list.indexOf(id) !== before) held = { id, list: [...others.slice(0, before), id, ...others.slice(before)] }
    }
  }
  function drop() {
    line = null
    const now = held?.list
    held = null
    if (now && now.join(' ') !== offered(screen).join(' ')) save(now)
  }
  const remove = (id: string) => ((shown = null), save(list.filter((o) => o !== id)))
  const add = (id: string) => { if (!list.includes(id) && !full) save([...list, id]) }
  function keys(e: KeyboardEvent, id: string) {
    if (e.key === 'Delete') return remove(id)
    const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key]
    const to = list.indexOf(id) + (by ?? 0)
    if (!by || to < 0 || to >= list.length) return
    e.preventDefault()
    const others = list.filter((o) => o !== id)
    save([...others.slice(0, to), id, ...others.slice(to)])
  }

  /** The screens with this shape: they usually want the same places. */
  const twins = $derived(screens.filter((s) => s !== screen && Math.abs(s.wide - screen.wide) < 0.05 && offered(s).join(' ') !== list.join(' ')))
  const usual = $derived(list.join(' ') === screen.usual.join(' '))

  // ---- One made by the user
  let mine = $state.raw<Column[] | null>(null)
  /** The line being dragged. */
  let line = $state<number | null>(null)
  let area = $state<HTMLElement>()
  const edges = $derived((mine ?? []).map((_, i, all) => all.slice(0, i + 1).reduce((sum, c) => sum + c.w, 0)))
  function slide(e: PointerEvent) {
    if (line === null || !mine || !area) return
    const r = area.getBoundingClientRect()
    mine = cut(mine, line, ((e.clientX - r.left) / r.width) * 24)
  }
  function nudge(e: KeyboardEvent, i: number) {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key]
    if (!by || !mine) return
    e.preventDefault()
    mine = cut(mine, i, edges[i] + by)
  }
  function split(i: number) {
    mine = mine!.map((c, n) => (n === i ? { ...c, rows: (c.rows % 3) + 1 } : c))
  }
  function keep() {
    const made = zones(mine!)
    const same = ready.find((l) => JSON.stringify(l.zones) === JSON.stringify(made))
    add(same?.id ?? written(mine!))
    mine = null
  }
</script>

{#snippet picture(id: string, live: boolean)}
  {#each parts(id) as zone, i (i)}<i class="part" role="presentation" style={at(zone)} onpointerenter={() => { if (live && !held) shown = zone }} onpointerleave={() => (shown = null)}></i>{/each}
{/snippet}

<svelte:window onpointermove={move} onpointerup={drop} onpointercancel={() => { held = null; line = null }} />
{#if screens.length > 1}
  <div class="desk" role="group" aria-label={tr('Screen')} style:aspect-ratio="{box.w} / {box.h}">
    {#each screens as s (s.id)}<button class="small" style={pct(s)} aria-pressed={s === screen} onclick={() => { picked = s.id; mine = null; shown = null }}>{s.title}</button>{/each}
  </div>
{/if}
<div class={['view', where[screen.id]]} style:aspect-ratio={screen.wide} style:width="min(100%, 680px, {Math.round(380 * screen.wide)}px)">
  {#if where[screen.id]}<div class="bar"></div>{/if}
  <div class="area" bind:this={area}>
    {#if mine}
      {#each mine as c, i (i)}
        <button class="column" style={at([edges[i] - c.w, 0, c.w, 24])} onclick={() => split(i)} aria-label={tr('Column {0}: {1} rows. Click to split it.', i + 1, c.rows)}>
          {#each { length: c.rows }, n (n)}<i></i>{/each}
        </button>
      {/each}
      {#each edges.slice(0, -1) as x, i (i)}
        <button class="line" style:left="{x / 0.24}%" onpointerdown={(e) => { e.preventDefault(); line = i }} onkeydown={(e) => nudge(e, i)} aria-label={tr('Line {0}: the arrows move it', i + 1)}></button>
      {/each}
    {:else}
      {#if shown}<div class="ghost" style={at(shown)}></div>{/if}
      <div class="panel" role="list" bind:this={panel} style:--wide={Math.min(2.4, Math.max(0.7, screen.wide))}>
        {#each list as id (id)}
          <div class={['lay', { held: held?.id === id }]} data-id={id} role="listitem" animate:flip={{ duration: 140 }}>
            <button class="grab" onpointerdown={(e) => down(e, id)} onkeydown={(e) => keys(e, id)} aria-label={name(id)} title={name(id)}>{@render picture(id, true)}</button>
            <button class="x" onclick={() => remove(id)} aria-label={tr('Remove {0}', name(id))}><i class="fa-solid fa-xmark"></i></button>
          </div>
        {:else}<small>{tr('Nothing here: on this screen the panel doesn\'t open.')}</small>{/each}
      </div>
    {/if}
  </div>
</div>
{#if mine}
  <p class="hint">{tr('Drag the lines to change the widths. Click a column to split it in rows.')}</p>
  <div class="tools">
    {#each [1, 2, 3, 4, 5] as n (n)}<button aria-pressed={mine.length === n} onclick={() => (mine = even(n))} aria-label={tr('Columns: {0}', n)}>{n}</button>{/each}
    <span>{tr('columns')}</span>
    <button onclick={() => (mine = null)}>{tr('Cancel')}</button>
    <button class="primary" onclick={keep}>{tr('Add it')}</button>
  </div>
{:else}
  <p class="hint">{tr('This is the panel as you will see it: drag to change the order, × to take one off, click one below to add it.')}</p>
  <div class="rest" bind:this={out} role="group" aria-label={tr('Not in the panel')} style:--wide={Math.min(2.4, Math.max(0.7, screen.wide))}>
    {#each rest as id (id)}
      <button class={['grab lay', { held: held?.id === id }]} onpointerdown={(e) => down(e, id)} onclick={() => add(id)} aria-label={tr('Add {0}', name(id))} title={name(id)}>{@render picture(id, false)}</button>
    {/each}
    <button disabled={full} onclick={() => { mine = even(3); shown = null }}><i class="fa-solid fa-plus"></i> {tr('Make your own')}</button>
  </div>
  {#if twins.length || !usual}
    <div class="tools">
      {#if twins.length}<button class="quiet" onclick={() => save(list, twins)}>{twins.length > 1 ? tr('Same on the other screens like this') : tr('Same on {0}', twins[0].title)}</button>{/if}
      {#if !usual}<button class="quiet" onclick={() => save(screen.usual)}>{tr('Back to the usual ones')}</button>{/if}
    </div>
  {/if}
{/if}

<style>
  .desk { position: relative; width: min(60%, 330px); margin: 4px auto 14px; }
  .small { position: absolute; height: auto; min-width: 0; padding: 0 2px; border: 2px solid var(--s1); border-radius: 7px; background: var(--s2); color: var(--dim); font-size: 12px; line-height: 1.2; overflow: hidden; }
  .small[aria-pressed='true'] { background: var(--s3); color: var(--tx); outline: 2px solid var(--gold); outline-offset: -4px; }
  .view { display: flex; flex-direction: column; margin: 0 auto; border-radius: 10px; overflow: hidden; background: linear-gradient(120deg, #22344a, #3b2f4a 60%, #4a3a2c); }
  .view.bottom { flex-direction: column-reverse; }
  .view.left { flex-direction: row; }
  .view.right { flex-direction: row-reverse; }
  .bar { flex: none; background: var(--bg); height: 12px; }
  .left .bar, .right .bar { width: 14px; height: auto; }
  .area { position: relative; flex: 1; }
  .panel { position: absolute; top: 10px; left: 50%; translate: -50%; width: max-content; max-width: calc(100% - 20px); min-height: 50px; padding: 10px; display: flex; flex-wrap: wrap; justify-content: center; align-items: center; gap: 10px; border-radius: 10px; background: var(--s1); box-shadow: 0 6px 20px rgb(0 0 0 / 0.35); }
  .lay { position: relative; }
  .grab { position: relative; display: block; height: 30px; aspect-ratio: var(--wide); padding: 0; background: none; cursor: grab; touch-action: none; }
  .grab:hover { background: none; }
  .part { position: absolute; border: 1.5px solid var(--s1); border-radius: 5px; background: #3c4350; transition: background 0.1s; }
  .panel .part:hover { background: var(--gold); }
  .held { opacity: 0.45; }
  .x { position: absolute; top: -9px; right: -9px; width: 20px; height: 20px; padding: 0; border-radius: 50%; background: var(--s3); font-size: 10px; opacity: 0; }
  .lay:hover .x, .x:focus-visible, .grab:focus-visible + .x { opacity: 1; }
  .ghost { position: absolute; border: 2px solid var(--gold); border-radius: 8px; background: color-mix(in srgb, var(--gold) 35%, transparent); pointer-events: none; }
  .column { position: absolute; height: auto; padding: 3px; display: flex; flex-direction: column; gap: 6px; background: none; }
  .column:hover { background: none; }
  .column i { flex: 1; width: 100%; border: 2px solid var(--gold); border-radius: 8px; background: color-mix(in srgb, var(--gold) 28%, transparent); }
  .column:hover i { background: color-mix(in srgb, var(--gold) 42%, transparent); }
  .line { position: absolute; top: 0; bottom: 0; width: 16px; height: auto; padding: 0; translate: -50%; background: none; cursor: ew-resize; touch-action: none; }
  .line:hover { background: none; }
  .line::after { content: ''; position: absolute; inset: 36% 5px; border-radius: 3px; background: #fff; }
  .hint { margin: 10px 0; text-align: center; font-size: 13px; color: var(--dim); }
  .rest, .tools { display: flex; flex-wrap: wrap; justify-content: center; align-items: center; gap: 12px; }
  .rest { min-height: 52px; padding: 8px 12px; border: 1px dashed var(--s3); border-radius: var(--r); }
  .rest .grab { opacity: 0.75; }
  .rest .grab:hover { opacity: 1; }
  .tools { gap: 6px; margin-top: 10px; }
  .tools span { margin: 0 14px 0 4px; color: var(--dim); }
  .tools [aria-pressed='true'], .tools .primary, .tools .primary:hover { background: var(--gold); color: var(--ink); font-weight: 600; }
  small { color: var(--dim); }
</style>
