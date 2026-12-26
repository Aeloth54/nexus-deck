<!-- The widgets of one screen, between the wallpaper and the icons. -->
<script lang="ts">
  import { connect, pc } from './link.svelte'
  import { ground, lift, shape, start } from './widgets/ground.svelte'
  import Widget from './widgets/Widget.svelte'

  start()
  connect(true)
  let size = $state({ w: innerWidth, h: innerHeight })
  $effect(() => shape(ground.widgets.map((w) => [w.x * size.w, w.y * size.h, w.w * size.w, w.h * size.h])))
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
  <div class="place" style:left="{widget.x * 100}%" style:top="{widget.y * 100}%" style:width="{widget.w * 100}%" style:height="{widget.h * 100}%"><Widget {widget} /></div>
{/each}
<div class="said" role="status">{pc.toast}</div>

<style>
  :global(html), :global(body) { background: transparent; }
  .place { position: fixed; }
  /* There's no room for it, but it can be read aloud. */
  .said { position: fixed; width: 1px; height: 1px; overflow: hidden; opacity: 0; }
</style>
