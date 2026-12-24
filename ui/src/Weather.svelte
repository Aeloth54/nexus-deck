<script lang="ts">
  import { tr } from './tr'
  import { pc } from './link.svelte'

  let { city }: { city: string } = $props()
  const w = $derived(pc.weather[city])
</script>

<div class="weather" aria-label={tr('Weather in {0}', city)}>
  <i class={w?.icon ?? 'fa-solid fa-cloud'}></i>
  <div>
    <b>{w ? `${w.temperature}°` : '–'}</b>
    <span>{w?.text ?? tr('Weather not available')}</span>
    <span>{city}{w?.max != null ? `, ${w.min}° / ${w.max}°` : ''}</span>
  </div>
</div>

<style>
  .weather { height: 100%; display: flex; align-items: center; justify-content: center; gap: 12px; padding: 6px 10px; }
  i { font-size: 26px; color: var(--blue); }
  div { min-width: 0; }
  b { font-size: 22px; font-weight: 650; line-height: 1.1; }
  span { display: block; font-size: 11px; color: var(--dim); overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
</style>
