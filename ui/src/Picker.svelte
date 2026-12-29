<script lang="ts">
  import { tr } from './tr'
  // A single panel to choose from: Spotify music or PC wallpapers.
  import { list, pc, pick, toast, type Source } from './link.svelte'

  let { source, onclose }: { source: Source; onclose: () => void } = $props()
  const tabs = [
    ['tracks', tr('Tracks')],
    ['albums', tr('Albums')],
    ['playlists', tr('Playlists')],
  ] as const
  let tab = $state<(typeof tabs)[number][0]>('tracks')
  const asked = $derived<Source>(source.from === 'spotify' ? { from: 'spotify', tab } : source)
  $effect(() => list(asked))

  function choose(n: number, queue = false) {
    pick(n, queue)
    if (queue) toast(tr('Added to the queue'))
    else onclose()
  }
</script>

<div class="picker" role="dialog" aria-label={source.from === 'spotify' ? 'Spotify' : tr('Wallpapers')}>
  <header>
    <button class="back" onclick={onclose}><i class="fa-solid fa-chevron-left"></i> {source.from === 'spotify' ? 'Spotify' : tr('Wallpapers')}</button>
    {#if source.from === 'spotify'}
      {#each tabs as [id, name] (id)}
        <button aria-pressed={tab === id} onclick={() => (tab = id)}>{name}</button>
      {/each}
    {/if}
  </header>
  {#if !pc.list}
    <p role="status">{tr('One moment…')}</p>
  {:else if !pc.list.length}
    <p>{tr('Nothing to show.')}</p>
  {:else if source.from === 'walls'}
    <div class="walls">
      {#each pc.list as item, n (n)}
        <button onclick={() => choose(n)} aria-label={item.name || tr('Wallpaper {0}', n + 1)}>
          {#if item.image}<img src="/image/{item.image}" alt="" loading="lazy" draggable="false" />{/if}
          {#if item.name}<span>{item.name}</span>{/if}
        </button>
      {/each}
    </div>
  {:else}
    <div class="cards">
      {#each pc.list as item, n (n)}
        <div class="card">
          <button class="play" onclick={() => choose(n)}>
            {#if item.image}<img src="/image/{item.image}" alt="" loading="lazy" draggable="false" />{:else}<i class="fa-solid fa-music"></i>{/if}
            <span><b>{item.name}</b><small>{item.detail}</small></span>
          </button>
          {#if tab === 'tracks'}
            <button class="queue" onclick={() => choose(n, true)} aria-label={tr('Add {0} to the queue', item.name)}><i class="fa-solid fa-plus"></i></button>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .picker { position: fixed; inset: 0; background: var(--page); display: flex; flex-direction: column; }
  header { height: var(--bar); flex: none; display: flex; gap: 4px; padding: 0 8px; }
  header button { padding: 0 12px; color: var(--dim); font-weight: 500; }
  header button[aria-pressed='true'] { color: var(--gold); }
  header .back { margin-right: auto; color: var(--gold); font-weight: 600; }
  p { margin: auto; color: var(--dim); }
  .walls, .cards { flex: 1; overflow-y: auto; display: grid; gap: var(--gap); padding: 0 10px 10px; align-content: start; overscroll-behavior: contain; }
  .walls { grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); }
  .walls span { position: absolute; left: 7px; bottom: 7px; max-width: calc(100% - 14px); padding: 3px 7px; border-radius: 6px; background: color-mix(in srgb, var(--bg) 75%, transparent); overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .walls button { position: relative; aspect-ratio: 16 / 9; border-radius: var(--r); overflow: hidden; background: var(--s1); }
  .walls img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .cards { grid-template-columns: repeat(auto-fill, minmax(240px, 1fr)); }
  .card { height: 60px; display: flex; background: var(--s1); border-radius: var(--r); overflow: hidden; }
  .play { flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; text-align: left; }
  .play img { width: 60px; height: 60px; object-fit: cover; flex: none; }
  .play > i { width: 60px; text-align: center; color: var(--dim); flex: none; }
  .play span { min-width: 0; }
  .play b, .play small { display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  small { font-size: 12px; color: var(--dim); }
  .queue { width: 48px; flex: none; color: var(--dim); }
  .card button:active, .walls button:active { background: var(--s3); }
</style>
