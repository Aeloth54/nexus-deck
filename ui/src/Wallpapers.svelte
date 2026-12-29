<script lang="ts">
  import { tr } from './tr'
  // Choosing the PC's wallpaper: a tab per group, and the photos of that group.
  import { onDestroy, untrack } from 'svelte'
  import { lookAtGroup, pc, showPhoto } from './link.svelte'

  let { onclose }: { onclose: () => void } = $props()
  let set = $state<string>()
  let screen = $state<number>()
  // When the wallpaper changes, from here or from elsewhere, so does the one marked.
  $effect(() => {
    void pc.desktop
    lookAtGroup(set, screen)
  })
  const groups = $derived(pc.groups)
  const here = $derived(set ?? groups?.set)
  /** The photos of the tab just chosen are not here yet. */
  const ready = $derived(!!groups && groups.set === here)

  /** Just touched: it's marked at once, the PC takes a moment. */
  let touched = $state<string | null>(null)
  let timer = 0
  onDestroy(() => {
    clearTimeout(timer)
    pc.groups = null
  })
  $effect(() => {
    void groups
    untrack(() => (touched = null))
  })
  function choose(id: string) {
    touched = id
    clearTimeout(timer)
    timer = window.setTimeout(() => (touched = null), 8000)
    showPhoto(groups!.set, groups!.screen, id)
  }
  function open(id: string) {
    if (id === here) return
    set = id
    screen = undefined
  }
  const marked = (id: string, n: number) => (touched ? touched === id : groups!.now === n)
  const tallest = $derived(Math.max(1, ...(groups?.screens.map((s) => s.h) ?? [])))
  /** Two identical screens are told apart by a number. */
  function title(n: number) {
    const same = groups!.screens.map((s, i) => ({ ...s, i })).filter((s) => s.name === groups!.screens[n].name)
    return same.length < 2 ? same[0].name : `${same[0].name}, ${same.findIndex((s) => s.i === n) + 1}`
  }
</script>

<div class="picker" role="dialog" aria-label={tr('Wallpapers')}>
  <header>
    <button class="back" onclick={onclose}><i class="fa-solid fa-chevron-left"></i> {tr('Wallpapers')}</button>
    <div class="tabs">
      {#each groups?.sets ?? [] as s (s.id)}
        <button aria-pressed={s.id === here} onclick={() => open(s.id)}>{s.name}</button>
      {/each}
    </div>
  </header>
  {#if !groups || !ready}
    <p role="status">{tr('One moment…')}</p>
  {:else}
    {#if groups.screens.length}
      <div class="screens">
        {#each groups.screens as s, n (n)}
          <button aria-pressed={n === groups.screen} aria-label={title(n)} onclick={() => (screen = n)} style:height="{(s.h / tallest) * 64}px" style:aspect-ratio="{s.w} / {s.h}">
            {#if s.image}<img src="/image/{s.image}" alt="" draggable="false" />{/if}
          </button>
        {/each}
      </div>
    {/if}
    {#key `${groups.set} ${groups.screens.length ? groups.screen : ''}`}
      {#if groups.photos.length}
        <div class="scroll"><div class={['photos', { wide: groups.shape > 2.5 }]}>
          {#each groups.photos as id, n (n)}
            <button aria-pressed={marked(id, n)} aria-label={tr('Wallpaper {0}', n + 1)} style:aspect-ratio={groups.shape} onclick={() => choose(id)}>
              <img src="/image/{id}" alt="" loading="lazy" draggable="false" onerror={(e) => ((e.currentTarget as HTMLElement).hidden = true)} />
              {#if marked(id, n)}<i class="fa-solid fa-circle-check"></i>{/if}
            </button>
          {/each}
        </div></div>
      {:else}
        <p>{tr('Nothing to show.')}</p>
      {/if}
    {/key}
  {/if}
</div>

<style>
  .picker { position: fixed; inset: 0; background: var(--page); display: flex; flex-direction: column; }
  header { height: var(--bar); flex: none; display: flex; gap: 4px; padding: 0 8px; }
  header button { height: 100%; flex: none; padding: 0 12px; color: var(--dim); font-weight: 500; }
  header button[aria-pressed='true'] { color: var(--gold); }
  header .back { margin-right: auto; color: var(--gold); font-weight: 600; }
  .tabs { min-width: 0; display: flex; gap: 4px; overflow-x: auto; }
  p { margin: auto; color: var(--dim); }
  .screens { flex: none; display: flex; justify-content: center; align-items: center; gap: 8px; padding: 4px 10px 12px; }
  .screens button { border-radius: 4px; overflow: hidden; background: var(--s2); outline: 2px solid var(--s3); }
  .screens button[aria-pressed='true'] { outline-color: var(--gold); }
  .scroll { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; }
  .photos { display: grid; gap: var(--gap); padding: 3px 10px 10px; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); }
  .photos.wide { grid-template-columns: repeat(auto-fill, minmax(280px, 1fr)); }
  .photos button { position: relative; border-radius: var(--r); overflow: hidden; background: var(--s1); }
  .photos button[aria-pressed='true'] { box-shadow: 0 0 0 2px var(--gold); }
  .photos i { position: absolute; right: 7px; top: 7px; border-radius: 50%; background: var(--bg); color: var(--gold); font-size: 18px; }
  img { width: 100%; height: 100%; object-fit: cover; display: block; }
  img:global([hidden]) { display: none; }
</style>
