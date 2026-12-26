<!-- Text and drawings measured in `em`, as big as their place allows. -->
<script lang="ts">
  import type { Snippet } from 'svelte'

  /** `again`: when it changes, so can the measures. */
  let { size, align, again, children }: { size: number; align: string; again: string; children: Snippet } = $props()
  let room: HTMLElement, inner: HTMLElement
  function fit() {
    inner.style.fontSize = '100px'
    const most = Math.min(room.clientWidth / inner.offsetWidth, room.clientHeight / inner.offsetHeight)
    if (Number.isFinite(most)) inner.style.fontSize = `${most * Math.min(size, 100)}px`
  }
  $effect(() => {
    void again
    fit()
  })
  $effect(() => {
    const watch = new ResizeObserver(fit)
    watch.observe(room)
    return () => watch.disconnect()
  })
</script>

<div class="room" bind:this={room} style:justify-content={align}><div class="inner" bind:this={inner}>{@render children()}</div></div>

<style>
  .room { width: 100%; height: 100%; min-height: 0; display: flex; align-items: center; }
  .inner { flex: none; width: max-content; line-height: 1; }
</style>
