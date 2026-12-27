<!-- The words of what is playing, a line at a time. They take the size and the colors of their place. -->
<script lang="ts">
  import { pc } from './link.svelte'
  import { lineAt, lineBy } from './song'
  import { tr } from './tr'

  /** `sample`: only to look at. `one`: just the line being sung. */
  let { sample = false, one = false }: { sample?: boolean; one?: boolean } = $props()
  const example = { timed: true, lines: [[0, tr('The words of the song')], [1, tr('go by with the music')], [2, tr('one line after the other')]] as [number, string][] }
  const m = $derived(pc.media)
  const words = $derived(sample ? example : pc.lyrics && m && pc.lyrics.title === m.title && pc.lyrics.artist === m.artist ? pc.lyrics : null)
  const lines = $derived(words?.lines ?? [])
  /** The eye needs a moment. */
  const EARLY = 250

  let at = $state(-1)
  $effect(() => {
    if (sample) {
      at = 1
      return
    }
    const { playing, time } = m ?? { playing: false, time: null }
    const since = pc.mediaAt
    const [from, length] = time ?? [0, 0]
    const all = lines, timed = words?.timed
    let timer = 0
    const look = () => {
      const now = from + (playing ? Date.now() - since : 0) + EARLY
      at = timed ? lineAt(all, now) : lineBy(all.length, now, length)
      if (!playing || !all.length) return
      const next = timed ? all[at + 1]?.[0] : ((at + 1) * length) / all.length
      if (next !== undefined && next > now) timer = window.setTimeout(look, Math.max(30, next - now))
    }
    look()
    return () => clearTimeout(timer)
  })

  let box = $state<HTMLElement>()
  let high = $state(0), wide = $state(0)
  let up = $state(0)
  $effect(() => {
    void [lines, wide, one]
    const now = box?.children[Math.max(0, at)] as HTMLElement | undefined
    up = now ? high / 2 - now.offsetTop - now.offsetHeight / 2 : 0
  })
</script>

<div class={['words', { one, timed: words?.timed }]} bind:clientHeight={high} bind:clientWidth={wide}>
  {#if !m && !sample}<p>{tr('Nothing playing')}</p>
  {:else if !words}<p>{m?.title}</p>
  {:else if !lines.length}<p>{m?.title}<small>{tr('No words found for this track')}</small></p>
  {:else}
    <div class="all" bind:this={box} style:transform="translateY({up}px)">
      {#each lines as [, text], i (i)}<span class={{ now: i === at, past: i < at }}>{text || '♪'}</span>{/each}
    </div>
  {/if}
</div>

<style>
  .words { position: relative; width: 100%; height: 100%; overflow: hidden; }
  .words:not(.one) { mask-image: linear-gradient(transparent, #000 22%, #000 78%, transparent); }
  .all { display: grid; transition: transform 0.45s cubic-bezier(0.2, 0.8, 0.2, 1); }
  span { padding: 0.22em 0; line-height: 1.25; opacity: 0.42; transition: opacity 0.3s, color 0.3s; text-wrap: balance; }
  .words:not(.timed) span { opacity: 0.8; }
  .timed .now { opacity: 1; color: var(--sung, inherit); }
  .one span:not(.now) { opacity: 0; }
  p { height: 100%; display: grid; align-content: center; gap: 0.3em; opacity: 0.7; margin: 0; }
  small { font-size: 0.7em; }
  @media (prefers-reduced-motion: reduce) { .all, span { transition: none; } }
</style>
