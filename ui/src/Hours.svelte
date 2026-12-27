<script lang="ts">
  import { pc } from './link.svelte'
  import { tr } from './tr'

  const long = (minutes: number) => (minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`)
</script>

<div class="hours">
  {#if pc.hours}
    <p><b>{long(pc.hours.minutes)}</b> {tr('at the PC today')}</p>
    <ul>{#each pc.hours.top as [name, minutes] (name)}<li><span>{name}</span><i>{long(minutes)}</i></li>{/each}</ul>
  {:else}<p>{tr('Turn it on in the Studio, in Games and apps')}</p>{/if}
</div>

<style>
  .hours { height: 100%; display: flex; flex-direction: column; justify-content: center; gap: 8px; padding: 10px 14px; overflow: hidden; }
  p { font-size: 12px; color: var(--dim); flex: none; }
  b { font-size: 20px; font-weight: 650; color: var(--tx); font-variant-numeric: tabular-nums; margin-right: 4px; }
  ul { list-style: none; padding: 0; min-height: 0; overflow: hidden; display: grid; gap: 4px; }
  li { display: flex; justify-content: space-between; gap: 12px; font-size: 13px; }
  span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  i { flex: none; font-style: normal; color: var(--dim); font-variant-numeric: tabular-nums; }
</style>
