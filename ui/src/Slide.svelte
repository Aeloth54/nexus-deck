<script lang="ts">
  import { decimal } from './tr'
  // A wide bar to drag with a finger, for the controls of the home.
  let { value, min, max, step, unit, label, look = '', onslide }: {
    value: number | null; min: number; max: number; step: number; unit: string; label: string
    look?: string; onslide: (v: number, end: boolean) => void
  } = $props()

  // While the finger drags, and shortly after, the value from the home is already old.
  let local = $state<number | null>(null)
  let timer = 0
  let dragging = false
  const now = $derived(local ?? value)
  const part = $derived(now === null ? 0 : Math.min(1, Math.max(0, (now - min) / (max - min))))
  const digits = $derived(step % 1 ? 1 : 0)

  function put(v: number, end: boolean) {
    const round = Math.round((v - min) / step) * step + min
    local = Math.min(max, Math.max(min, +round.toFixed(2)))
    onslide(local, end)
    clearTimeout(timer)
    if (end) timer = window.setTimeout(() => (local = null), 2500)
  }
  function at(e: PointerEvent, end = false) {
    const r = (e.currentTarget as Element).getBoundingClientRect()
    put(min + ((e.clientX - r.left) / r.width) * (max - min), end)
  }
  function key(e: KeyboardEvent) {
    const by = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[e.key]
    if (!by) return
    e.preventDefault()
    put((now ?? min) + by * Math.max(step, (max - min) / 20), true)
  }
</script>

<div class="line">
  <span class="name">{label}</span>
  <b>{now === null ? '–' : look === 'hue' ? '' : `${decimal(now, digits)}${unit}`}</b>
</div>
<div
  class={['bar', look]} role="slider" tabindex="0" aria-label={label} aria-valuemin={min} aria-valuemax={max} aria-valuenow={now ?? undefined}
  onpointerdown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); dragging = true; at(e) }}
  onpointermove={(e) => dragging && at(e)}
  onpointerup={(e) => { if (dragging) at(e, true); dragging = false }}
  onpointercancel={() => { dragging = false; local = null }}
  onkeydown={key}
>
  {#if !look}<i style:transform="scaleX({part})"></i>{/if}
  {#if now !== null}<span class="knob" style:left="{part * 100}%"></span>{/if}
</div>

<style>
  .line { display: flex; justify-content: space-between; font-size: 13px; color: var(--dim); margin-bottom: 5px; min-height: 19px; }
  b { color: var(--tx); font-variant-numeric: tabular-nums; }
  .bar { position: relative; height: 46px; border-radius: 12px; background: var(--s2); overflow: hidden; touch-action: none; }
  i { position: absolute; inset: 0; background: var(--blue); opacity: 0.55; transform-origin: 0 0; }
  .knob { position: absolute; top: 8px; bottom: 8px; width: 4px; margin-left: -2px; border-radius: 2px; background: #fff; box-shadow: 0 0 0 1px rgb(0 0 0 / 0.35); }
  .warm { background: linear-gradient(to right, #ffa757, #ffe4c4, #fff, #dbe6ff); }
  .hue { background: linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00); }
</style>
