<script lang="ts">
  import type { Grid } from './link.svelte'
  import Tile from './Tile.svelte'

  // `folder`: index of the folder, if these are its items.
  let { grid, page, folder, onfolder }: {
    grid: Grid
    page: string
    folder?: number
    onfolder?: (i: number) => void
  } = $props()
</script>

<section style:--cols={grid.cols} style:--rows={grid.rows}>
  {#each grid.items as item (item.i)}<Tile {item} {page} {folder} {onfolder} />{/each}
</section>

<style>
  section {
    height: 100%; display: grid; gap: var(--gap); padding: 0 10px 9px;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr)); grid-template-rows: repeat(var(--rows), minmax(0, 1fr));
  }
</style>
