<script lang="ts">
  import { tr } from './tr'
  import { clock } from './clock.svelte'
  import { media, pc } from './link.svelte'

  const m = $derived(pc.media)
  const done = $derived.by(() => {
    if (!m?.time) return null
    const [position, length] = m.time
    const passed = m.playing ? Math.max(0, clock.now - pc.mediaAt) : 0
    return Math.min(1, (position + passed) / length)
  })
</script>

<div class="media" style:--accent={m?.accent}>
  <span class="cover">
    {#if m?.cover}<img src="/image/{m.cover}" alt="" draggable="false" />{:else}<i class="fa-solid fa-music"></i>{/if}
  </span>
  <div class="text">
    <b>{m?.title || tr('Nothing playing')}</b>
    <span>{m?.artist ?? ''}</span>
    {#if m}
      <div class="keys">
        <button onclick={() => media('previous')} aria-label={tr('Previous track')}><i class="fa-solid fa-backward-step"></i></button>
        <button onclick={() => media('toggle')} aria-label={m.playing ? tr('Pause') : tr('Play')}>
          <i class="fa-solid {m.playing ? 'fa-pause' : 'fa-play'}"></i>
        </button>
        <button onclick={() => media('next')} aria-label={tr('Next track')}><i class="fa-solid fa-forward-step"></i></button>
      </div>
      {#if done !== null}<div class="bar"><i style:transform="scaleX({done})"></i></div>{/if}
    {/if}
  </div>
</div>

<style>
  .media { height: 100%; display: flex; align-items: center; gap: 11px; padding: 9px; }
  .cover {
    height: 100%; aspect-ratio: 1; max-width: 44%; flex: none; border-radius: 7px; overflow: hidden;
    background: var(--s2); display: grid; place-items: center; font-size: 22px; color: var(--dim);
  }
  img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .text { min-width: 0; flex: 1; }
  .text b, .text > span { display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .text b { font-size: 14px; }
  .text > span { font-size: 12px; color: var(--dim); min-height: 1em; }
  .keys { display: flex; margin: 2px 0 0 -10px; }
  .keys button { flex: 0 1 44px; height: 32px; font-size: 15px; border-radius: 8px; }
  .keys button:active { background: var(--s3); }
  .bar { height: 3px; border-radius: 2px; background: var(--s3); overflow: hidden; }
  .bar i { display: block; height: 100%; background: var(--accent, var(--blue)); transform-origin: 0 0; }
</style>
