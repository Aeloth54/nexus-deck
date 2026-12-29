<!-- What a physical fader is moving, for a moment: to look at the PC and not at the deck. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import Icon from '../Icon.svelte'
  import { pc } from '../link.svelte'
  import { theme } from '../theme.svelte'
  import { tr } from '../tr'
  import { bar, hint } from './host.svelte'

  let { gap }: { gap: number } = $props()
  const STAY = 1500
  /** A lever that stands still can waver by one. */
  const MOVED = 2

  /** The faders on show, from the first. */
  let shown = $state.raw<number[]>([])
  const timers = new Map<number, ReturnType<typeof setTimeout>>()
  let last: { flipped: boolean; faders: { target: string; v: number | null }[] } | null = null
  /** Where each one was the last time it was seen moving. */
  let rest: (number | null)[] = []

  function off(i?: number) {
    for (const [at, timer] of timers) if (i === undefined || i === at) (clearTimeout(timer), timers.delete(at))
    shown = i === undefined ? [] : shown.filter((at) => at !== i)
  }
  $effect(() => {
    const now = pc.faders
    const wanted = bar.levels
    untrack(() => {
      if (!now || !wanted || now.link !== 'connected' || now.calibrating) {
        last = null
        return off()
      }
      // Positions read for the first time, or that changed name, aren't movements.
      const same = last && last.flipped === now.flipped && last.faders.length === now.faders.length
      if (!same) (off(), (rest = []))
      now.faders.forEach(({ target, v }, i) => {
        if (!same || last!.faders[i].target !== target || rest[i] == null || v === null) {
          rest[i] = v
          return off(i)
        }
        if (!target || Math.abs(v - rest[i]!) < MOVED) return
        rest[i] = v
        clearTimeout(timers.get(i))
        timers.set(i, setTimeout(() => off(i), STAY))
        if (!shown.includes(i)) shown = [...shown, i].sort((a, b) => a - b)
      })
      last = now
    })
  })
  $effect(() => () => off())

  const rows = $derived(shown.flatMap((i) => {
    const fader = pc.faders?.faders[i]
    if (!fader) return []
    const what = pc.faders!.choices.find((c) => c.id === fader.target)
    return [{ i, v: fader.v ?? 0, name: what?.name ?? fader.target, icon: what?.icon ?? 'fa-solid fa-sliders', muted: !!pc.volumes[fader.target]?.muted }]
  }))

  let box = $state<HTMLElement>()
  let spot = $state({ x: 0, y: 0 })
  $effect(() => {
    void [bar.edge, gap, theme.id]
    if (!box) return
    const el = box
    const settle = () => {
      const { innerWidth: W, innerHeight: H } = window
      const [w, h] = [el.offsetWidth, el.offsetHeight]
      const off = gap + (bar.edge === 'left' || bar.edge === 'right' ? 56 : 40) + 10
      const [x, y] = { top: [(W - w) / 2, off], bottom: [(W - w) / 2, H - off - h], left: [off, (H - h) / 2], right: [W - off - w, (H - h) / 2] }[bar.edge]
      spot = { x: Math.round(x), y: Math.round(y) }
      hint([spot.x, spot.y, w, h])
    }
    // Behind a game the page isn't drawn, and the watch says nothing until it's seen.
    untrack(settle)
    const watch = new ResizeObserver(settle)
    watch.observe(el)
    return () => (watch.disconnect(), hint(null))
  })
</script>

{#if rows.length}
  <div class="levels" bind:this={box} style:left="{spot.x}px" style:top="{spot.y}px" role="status">
    {#each rows as { i, v, name, icon, muted } (i)}
      <div class={{ muted }}>
        <span class="icon"><Icon icon={muted ? 'fa-solid fa-volume-xmark' : icon} /></span>
        <span class="name">{name}{#if muted}<small>{tr('Muted')}</small>{/if}</span>
        <b>{v}</b>
        <span class="track"><i style:transform="scaleX({v / 100})"></i></span>
      </div>
    {/each}
  </div>
{/if}

<style>
  .levels { position: fixed; width: 300px; padding: 12px 16px 14px; display: grid; gap: 14px; border-radius: 12px; background: var(--sheet); border: 1px solid var(--s3); }
  :global(:root.real) .levels { border-radius: 8px; }
  .levels > div { display: grid; grid-template-columns: 22px 1fr auto; gap: 8px 10px; align-items: center; }
  .icon { font-size: 16px; color: var(--blue); text-align: center; }
  .name { font-size: 14px; font-weight: 600; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  small { margin-left: 8px; font-size: 12px; font-weight: 400; color: var(--dim); }
  b { font-size: 18px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .track { grid-column: 1 / -1; height: 6px; border-radius: 3px; background: var(--s3); overflow: hidden; }
  .track i { display: block; height: 100%; background: var(--blue); transform-origin: 0 0; }
  .muted .icon { color: var(--dim); }
  .muted .track i { background: var(--dim); }
</style>
