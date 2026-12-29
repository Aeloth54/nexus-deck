<!-- The apps pinned in the Start menu: they are dragged to move them, and one onto another to make a group. -->
<script lang="ts">
  import { tr } from '../tr'
  import { bar, icons, saveTiles, wantIcon } from './host.svelte'
  import { joined, placed, type Pinned, type Tile } from './tiles'

  let { on, inside = $bindable(null), go, menu }: { /** The one the keyboard is on. */ on: number; /** The group that is open. */ inside: number | null; go(app: Pinned, at: number): void; menu(e: MouseEvent, app: Pinned): void } = $props()

  const group = $derived(inside === null ? null : bar.tiles[inside])
  const list = $derived<Tile[]>(group ? group.items.map((i) => ({ ...i, items: [] })) : bar.tiles)
  $effect(() => bar.tiles.forEach((t) => (t.items.length ? t.items : [t]).forEach((a) => wantIcon(a.path))))
  $effect(() => {
    if (inside !== null && !bar.tiles[inside]?.items.length) inside = null
  })

  let box = $state<HTMLElement>()
  let held = $state<{ from: number; x: number; y: number; dx: number; dy: number; moving: boolean; at: number; onto: number | null } | null>(null)
  let dropped = false
  function down(e: PointerEvent, from: number) {
    if (e.button || group) return
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    held = { from, x: e.clientX, y: e.clientY, dx: 0, dy: 0, moving: false, at: from, onto: null }
  }
  function move(e: PointerEvent) {
    if (!held || !box) return
    ;[held.dx, held.dy] = [e.clientX - held.x, e.clientY - held.y]
    if (!held.moving && Math.hypot(held.dx, held.dy) < 6) return
    held.moving = true
    held.onto = null
    const all = [...box.querySelectorAll<HTMLElement>('[data-tile]')]
    const under = all.findIndex((el, i) => {
      const r = el.getBoundingClientRect()
      return i !== held!.from && e.clientX >= r.left && e.clientX < r.right && e.clientY >= r.top && e.clientY < r.bottom
    })
    if (under < 0) return
    const r = all[under].getBoundingClientRect()
    const part = (e.clientX - r.left) / r.width
    // On its middle they join, on its sides it goes next to it.
    if (part > 0.28 && part < 0.72) held.onto = under
    else held.at = under + (part >= 0.5 ? 1 : 0) - (held.from < under ? 1 : 0)
  }
  function up(save: boolean) {
    if (held?.moving) {
      if (save) saveTiles(held.onto === null ? placed(bar.tiles, held.from, held.at) : joined(bar.tiles, held.from, held.onto, tr('Group')))
      dropped = true
      setTimeout(() => (dropped = false))
    }
    held = null
  }
  function touch(tile: Tile, at: number) {
    if (dropped) return
    if (tile.items.length) inside = at
    else go(tile, at)
  }
  /** Where the held one would go, among the others. */
  const place = (i: number) => (!held?.moving || held.onto !== null || i === held.from ? undefined : (i < held.from ? i : i - 1) === held.at ? 'before' : (i < held.from ? i : i - 1) === held.at - 1 ? 'after' : undefined)
</script>

{#if group}
  <header>
    <button onclick={() => (inside = null)} aria-label={tr('Back')}><i class="fa-solid fa-arrow-left"></i></button>
    <input value={group.name} aria-label={tr('Name of the group')} maxlength="60" spellcheck="false" onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()} onchange={(e) => saveTiles(bar.tiles.map((t, i) => (i === inside ? { ...t, name: e.currentTarget.value.trim() || t.name } : t)))} />
  </header>
{/if}
<div class="tiles" bind:this={box}>
  {#each list as tile, i (tile.path || `g${i}`)}
    <button
      class={['tile', { on: on === i, held: held?.moving && held.from === i, onto: held?.onto === i }, place(i)]} data-tile={i}
      style:translate={held?.moving && held.from === i ? `${held.dx}px ${held.dy}px` : undefined}
      onpointerdown={(e) => down(e, i)} onpointermove={move} onpointerup={() => up(true)} onpointercancel={() => up(false)}
      onclick={() => touch(tile, i)} oncontextmenu={(e) => (tile.items.length ? e.preventDefault() : menu(e, tile))} title={tile.name}
    >
      {#if tile.items.length}
        <span class="group">{#each tile.items.slice(0, 4) as one (one.path)}{#if icons[one.path]}<img src={icons[one.path]} alt="" draggable="false" />{:else}<i class="fa-solid fa-window-maximize"></i>{/if}{/each}</span>
      {:else if icons[tile.path]}<img src={icons[tile.path]} alt="" draggable="false" />{:else}<i class="fa-solid fa-window-maximize"></i>{/if}
      <b>{tile.name}</b>
    </button>
  {/each}
</div>

<style>
  .tiles { display: grid; grid-template-columns: repeat(var(--columns, 6), minmax(0, 1fr)); gap: 4px; }
  .tile { position: relative; min-width: 0; padding: 12px 4px 8px; display: grid; justify-items: center; gap: 8px; border-radius: 10px; touch-action: none; }
  .tile:hover, .on { background: var(--s2); }
  .tile > img, .tile > i, .group { width: 32px; height: 32px; display: grid; place-items: center; font-size: 24px; color: var(--dim); }
  .group { grid-template-columns: 1fr 1fr; gap: 3px; padding: 3px; border-radius: 8px; background: var(--s3); }
  .group img { width: 11px; height: 11px; }
  .group i { font-size: 9px; }
  b { width: 100%; font-size: 12px; font-weight: 500; text-align: center; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .held { z-index: 1; background: var(--s3); cursor: grabbing; pointer-events: none; opacity: 0.92; }
  .onto { background: var(--s3); outline: 2px solid var(--gold); outline-offset: -2px; }
  :is(.before, .after)::before { content: ''; position: absolute; top: 10px; bottom: 10px; left: -3px; width: 2px; border-radius: 1px; background: var(--gold); }
  .after::before { left: auto; right: -3px; }
  header { display: flex; align-items: center; gap: 6px; padding: 4px 0 6px; }
  header button { width: 32px; height: 32px; border-radius: 7px; color: var(--dim); }
  header button:hover { background: var(--s2); }
  input { flex: 1; min-width: 0; height: 32px; padding: 0 8px; border-radius: 7px; border: 1px solid transparent; background: none; color: var(--tx); font: inherit; font-weight: 600; outline: none; }
  input:is(:hover, :focus) { background: var(--s2); border-color: var(--s3); }
</style>
