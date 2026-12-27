<!-- The widgets of one screen, between the wallpaper and the icons. -->
<script lang="ts">
  import { connect, pc } from './link.svelte'
  import { ground, lift, shape, start, waves } from './widgets/ground.svelte'
  import { fitting, full, tinted } from './widgets/look'
  import Widget from './widgets/Widget.svelte'
  import type { Widget as Item } from './widgets/widgets'

  start()
  connect(true)
  let size = $state({ w: innerWidth, h: innerHeight })
  $effect(() => shape(ground.widgets.map((w) => [w.x * size.w, w.y * size.h, w.w * size.w, w.h * size.h])))
  const places: Record<string, HTMLElement> = $state({})
  const over = (a: Item, b: Item) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
  /** What Nexus needs to draw a wave by itself, in pixels. */
  function wave(item: Item, index: number) {
    const canvas = places[item.id]?.querySelector('canvas')
    // Below another widget it stays in the page: the ones of Nexus are above everything.
    if ((item.kind !== 'sound' && item.kind !== 'voice') || !canvas || ground.widgets.slice(index + 1).some((other) => over(item, other))) return []
    const look = tinted(full(item), pc.media)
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
    waves(ground.widgets.flatMap(wave))
  })
  /** A click on the desktop, where a widget is: the window came up to answer it. */
  function touch(x: number, y: number) {
    const there = document.elementFromPoint(x, y)
    if (there instanceof HTMLTextAreaElement) there.focus()
    else there?.closest('button')?.click()
  }
  Object.assign(window, { nexusTouch: touch })
  /** Only a note being written has a menu: copy, paste. */
  const menu = (e: Event) => !(e.target instanceof HTMLTextAreaElement) && e.preventDefault()
</script>

<!-- With the icons hidden the clicks come straight here. -->
<svelte:window onclick={(e) => e.isTrusted && e.target instanceof HTMLTextAreaElement && lift()} oncontextmenu={menu} onresize={() => (size = { w: innerWidth, h: innerHeight })} />

{#each ground.widgets as widget (widget.id)}
  <div class="place" bind:this={places[widget.id]} style:left="{widget.x * 100}%" style:top="{widget.y * 100}%" style:width="{widget.w * 100}%" style:height="{widget.h * 100}%"><Widget {widget} /></div>
{/each}
<div class="said" role="status">{pc.toast}</div>

<style>
  :global(html), :global(body) { background: transparent; }
  .place { position: fixed; }
  /* There's no room for it, but it can be read aloud. */
  .said { position: fixed; width: 1px; height: 1px; overflow: hidden; opacity: 0; }
</style>
