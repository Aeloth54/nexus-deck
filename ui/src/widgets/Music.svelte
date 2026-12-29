<!-- What is playing, with its buttons. -->
<script lang="ts">
  import { media, pc } from '../link.svelte'
  import { tr } from '../tr'
  import type { Look } from './look'

  let { look, sample }: { look: Look; sample: boolean } = $props()
  const m = $derived(pc.media)
  const title = $derived(m?.title || (sample ? tr('Title of the song') : tr('Nothing playing')))
  const artist = $derived(m?.artist || (sample ? tr('Artist') : ''))
</script>

<div class={['all', look.style, look.align]} style:font-size="{(14 * look.size) / 100}px">
  {#if look.style !== 'text'}<span class="art">{#if m?.cover}<img src="/image/{m.cover}" alt="" draggable="false" />{:else}<i class="fa-solid fa-music"></i>{/if}</span>{/if}
  <div class="about">
    <b>{title}</b>
    {#if artist}<span>{artist}</span>{/if}
    {#if (m || sample) && look.style !== 'text'}
      <div class="keys">
        <button onclick={() => media('previous')} aria-label={tr('Previous track')}><i class="fa-solid fa-backward-step"></i></button>
        <button onclick={() => media('toggle')} aria-label={m?.playing ? tr('Pause') : tr('Play')}><i class="fa-solid {m?.playing ? 'fa-pause' : 'fa-play'}"></i></button>
        <button onclick={() => media('next')} aria-label={tr('Next track')}><i class="fa-solid fa-forward-step"></i></button>
      </div>
    {/if}
  </div>
</div>

<style>
  .all { position: relative; height: 100%; display: flex; align-items: center; gap: 1em; }
  .art { height: 100%; aspect-ratio: 1; max-width: 45%; flex: none; display: grid; place-items: center; overflow: hidden; border-radius: 10px; background: var(--s2); color: var(--dim); font-size: 1.6em; }
  img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .about { flex: 1; min-width: 0; line-height: 1.35; }
  b, .about > span { display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  b { font-size: 1.15em; font-weight: 600; }
  .about > span { color: var(--dim); }
  .keys { display: flex; margin: 0.35em 0 0 -0.5em; }
  .center .keys { justify-content: center; margin-left: 0; }
  .right .keys { justify-content: flex-end; margin: 0.35em -0.5em 0 0; }
  .keys button { width: 2.4em; height: 2.1em; border-radius: 8px; color: var(--accent); }
  .keys button:hover { background: var(--s2); }
  .cover { flex-direction: column; justify-content: center; gap: 0.7em; }
  .cover .art { flex: 0 1 auto; min-height: 0; height: auto; width: min(100%, 100cqh - 4em); max-width: none; }
  .cover .about { flex: none; width: 100%; }
</style>
