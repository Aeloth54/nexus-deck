<script lang="ts">
  import { tr } from './tr'
  import Icon from './Icon.svelte'
  import { confirmVolume, dragVolume, endDrag, mute, openPanel, pc, type Item } from './link.svelte'

  let { item }: { item: Item } = $props()
  const id = $derived(item.target ?? '')
  const volume = $derived(pc.volumes[id])
  const muted = $derived(volume?.muted ?? false)
  /** Lights and other home items aren't "muted". */
  const home = $derived(id.startsWith('ha:'))
  /** The brightness of a monitor: nothing to turn off. */
  const light = $derived(id.startsWith('light:'))
  const silent = $derived(home ? tr('Off') : tr('Muted'))
  // With the app closed and no value chosen it starts from 100, as Windows does.
  const asking = $derived(pc.sure?.id === id)
  const level = $derived(volume ? (volume.level ?? 100) : null)
  const known = $derived(volume?.level != null)

  let from: { finger: number; x: number; value: number } | null = null
  let moved = false
  // Holding the finger still opens all the controls of the item.
  let timer = 0

  function down(e: PointerEvent) {
    e.stopPropagation()
    if (level === null || from) return
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    from = { finger: e.pointerId, x: e.clientX, value: level }
    moved = false
    clearTimeout(timer)
    const entity = id.slice(3)
    if (home && pc.home[entity]?.panel)
      timer = window.setTimeout(() => {
        from = null
        moved = true
        navigator.vibrate?.(30)
        openPanel(entity)
      }, 600)
  }
  function move(e: PointerEvent) {
    if (from?.finger !== e.pointerId) return
    const dx = e.clientX - from.x
    if (!moved && Math.abs(dx) < 8) return
    moved = true
    clearTimeout(timer)
    dragVolume(id, from.value + (dx / (e.currentTarget as HTMLElement).clientWidth) * 100)
  }
  function up(e: PointerEvent) {
    if (from && from.finger !== e.pointerId) return
    clearTimeout(timer)
    from = null
    endDrag(id, e.type === 'pointercancel')
  }
  function key(e: KeyboardEvent) {
    const step = { ArrowUp: 5, ArrowRight: 5, ArrowDown: -5, ArrowLeft: -5 }[e.key]
    if (!step || level === null) return
    e.preventDefault()
    moved = false
    dragVolume(id, level + step)
    endDrag(id)
  }
</script>

<button
  class={{ asking, muted: muted && !home, off: !volume?.active || (muted && home) }}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  onkeydown={key}
  oncontextmenu={(e) => e.preventDefault()}
  onclick={() => !moved && level !== null && (asking ? confirmVolume() : !light && mute(id))}
  aria-label="{item.name}, {asking ? tr('tap again to confirm {0}', level) : muted ? silent.toLowerCase() : known ? level : tr('not available')}"
>
  <span class="icon"><Icon icon={item.icon} /></span>
  <span class="name">{asking ? tr('Tap again') : item.name}</span>
  <b>{muted && !asking ? silent : known ? level : '–'}</b>
  <span class="track"><i style:transform="scaleX({known ? (level ?? 0) / 100 : 0})"></i></span>
</button>

<style>
  button {
    width: 100%; height: 100%; position: relative; display: grid; align-items: center; text-align: left;
    grid-template-columns: 22px 1fr auto; gap: 7px; padding: 0 10px; touch-action: none;
  }
  .icon { font-size: 19px; color: var(--blue); }
  .name { font-size: 13px; font-weight: 500; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  b { font-size: 19px; font-weight: 650; font-variant-numeric: tabular-nums; }
  .track { position: absolute; inset: auto 0 0; height: 4px; background: var(--s3); }
  .track i { display: block; height: 100%; background: var(--blue); transform-origin: 0 0; }
  .muted .icon, .muted b, .asking .name, .asking b { color: var(--bad); }
  .muted b { font-size: 12px; }
  .muted .track i { opacity: 0.25; }
  .off b { font-size: 14px; }
  .off { color: var(--dim); }
  .off .icon { color: var(--dim); }
  .off .track i { background: var(--dim); }
</style>
