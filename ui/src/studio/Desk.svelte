<script lang="ts">
  import { decimal, locale, tr } from '../tr'
  // Where the screens are and how big they are.
  import { toast } from '../link.svelte'
  import { openMenu } from './context.svelte'
  import { around, desk, hold, release, save, title, type Monitor, type Place } from './monitors.svelte'

  const now = $derived(desk.now!)
  const monitors = $derived(now.monitors)
  let picked = $state('')
  let drag: { id: string; x: number; y: number; from: Place } | null = null
  // During the gesture the scale stands still, or the screen would slip from under the mouse.
  let still = $state<Place | null>(null)
  const box = $derived(still ?? around(monitors.map((m) => m.place)))
  let width = $state(800)
  const zoom = $derived(Math.min(width / box.w, 300 / box.h))
  const chosen = $derived(monitors.find((m) => m.id === picked) ?? monitors.find((m) => m.primary) ?? monitors[0])
  const moved = $derived(monitors.some((m) => (['x', 'y', 'w', 'h'] as const).some((k) => Math.abs(m.place[k] - m.guessed[k]) > 0.5)))

  const ratios = ['4:3', '5:4', '3:2', '16:10', '16:9', '21:9', '32:9']
  /** The aspect ratio of the resolution, with the name printed on the boxes. */
  function shape(m: Monitor) {
    const r = Math.max(m.area.w, m.area.h) / Math.min(m.area.w, m.area.h)
    const near = ratios.map((n) => [n, n === '21:9' ? 64 / 27 : +n.split(':')[0] / +n.split(':')[1]] as const)
    return near.find(([, v]) => Math.abs(v - r) < 0.05)?.[0] ?? `${decimal(r, 2)}:1`
  }
  const comma = (n: number) => n.toLocaleString(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 })

  function keep() {
    now.settings.places = Object.fromEntries(monitors.map((m) => [m.id, { ...m.place }]))
    save()
  }
  function reset() {
    now.settings.places = {}
    now.settings.panels = {}
    save()
  }
  /** Nexus works out the measures again, and the screens next to it move accordingly. */
  function panel(change: { inches?: number; ratio?: string }) {
    const next = { ...chosen.panel, ...change }
    if (!(next.inches >= 5 && next.inches <= 200)) return toast(tr('The inches of a screen go from 5 to 200'))
    now.settings.panels[chosen.id] = next
    save()
  }
  function down(e: PointerEvent, m: Monitor) {
    if (e.button) return
    picked = m.id
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    drag = { id: m.id, x: e.clientX, y: e.clientY, from: { ...m.place } }
    still = { ...box }
    hold()
  }
  /** The edge of another screen, if less than 12 mm away. */
  function snap(v: number, size: number, edges: number[]) {
    const near = edges.flatMap((e) => [e, e - size]).filter((e) => Math.abs(e - v) < 12)
    return near.sort((a, b) => Math.abs(a - v) - Math.abs(b - v))[0] ?? Math.round(v)
  }
  function move(e: PointerEvent) {
    const m = monitors.find((m) => m.id === drag?.id)
    if (!m || !drag) return
    const others = monitors.filter((o) => o !== m).map((o) => o.place)
    m.place.x = snap(drag.from.x + (e.clientX - drag.x) / zoom, m.place.w, others.flatMap((o) => [o.x, o.x + o.w]))
    m.place.y = snap(drag.from.y + (e.clientY - drag.y) / zoom, m.place.h, others.flatMap((o) => [o.y, o.y + o.h]))
  }
  function up() {
    if (!drag) return
    const m = monitors.find((m) => m.id === drag!.id)
    const changed = m && (m.place.x !== drag.from.x || m.place.y !== drag.from.y)
    drag = still = null
    release()
    if (changed) keep()
  }
  function context(e: MouseEvent, m: Monitor) {
    picked = m.id
    openMenu(e, [{ icon: 'fa-solid fa-arrow-rotate-left', name: tr('Restore the monitors’ positions and sizes'), off: !moved, run: reset }])
  }
</script>

<article>
  <div bind:clientWidth={width}></div>
  <div class="map" style:width="{box.w * zoom}px" style:height="{box.h * zoom}px">
    {#each monitors as m (m.id)}
      <button
        class={['screen', { on: chosen?.id === m.id }]}
        style="left: {(m.place.x - box.x) * zoom}px; top: {(m.place.y - box.y) * zoom}px; width: {m.place.w * zoom}px; height: {m.place.h * zoom}px"
        onpointerdown={(e) => down(e, m)} onpointermove={move} onpointerup={up} onpointercancel={up} onfocus={() => (picked = m.id)} oncontextmenu={(e) => context(e, m)}
      >
        <b>{title(m)}</b>
        <small>{comma(m.panel.inches)}″{m.primary ? tr(', main') : ''}</small>
      </button>
    {/each}
  </div>
</article>
{#if chosen}
  <article class="fields">
    <h2>{title(chosen)}</h2>
    <div class="three">
      <div><span class="label">{tr('Resolution')}</span><span class="fact">{chosen.area.w} × {chosen.area.h}</span></div>
      <div><label for="inches">{tr('Inches')}</label><input id="inches" type="number" min="5" max="200" step="0.1" value={chosen.panel.inches} onchange={(e) => { panel({ inches: e.currentTarget.valueAsNumber }); e.currentTarget.value = `${chosen.panel.inches}` }} /></div>
      <div>
        <label for="ratio">{tr('Aspect ratio')}</label>
        <select id="ratio" value={chosen.panel.ratio} onchange={(e) => panel({ ratio: e.currentTarget.value })}>
          <option value="">{shape(chosen)}{tr(', from the resolution')}</option>
          {#each ratios as r (r)}<option value={r}>{r}</option>{/each}
        </select>
      </div>
    </div>
    <p>{tr('It measures')} {comma(chosen.place.w / 10)} × {comma(chosen.place.h / 10)} {tr('cm, worked out from these three values.')}</p>
  </article>
{/if}
<div class="row">
  <p class="grow">{tr('Drag the screens to match your desk. Mouse and wallpapers follow these positions.')}</p>
  {#if moved}<button onclick={reset}>{tr('Restore the monitors’ values')}</button>{/if}
</div>

<style>
  article { padding: 16px; }
  .map { position: relative; margin: 0 auto; }
  .map .screen { position: absolute; padding: 8px; height: auto; overflow: hidden; border-radius: 4px; background: var(--s3); outline: 2px solid var(--s1); cursor: grab; touch-action: none; display: grid; place-content: center; text-align: center; }
  .map .screen.on { outline-color: var(--gold); z-index: 1; }
  b { font-weight: 500; }
  small { color: var(--dim); }
  .three { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; }
  .label { color: var(--dim); font-size: 12px; display: block; }
  .fact { display: block; line-height: 34px; }
</style>
