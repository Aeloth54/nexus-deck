<script lang="ts">
  import { tr } from './tr'
  import Forecast from './Forecast.svelte'
  import { pc } from './link.svelte'

  let { city }: { city: string } = $props()
  const w = $derived(pc.weather[city])
  let more = $state<HTMLDialogElement>()
</script>

<button class="weather" disabled={!w} onclick={() => more?.showModal()} aria-label={w ? tr('Weather in {0}: {1} degrees, {2}. Tap for the next days.', city, w.temperature, w.text) : tr('Weather in {0}', city)}>
  <i class={w?.icon ?? 'fa-solid fa-cloud'}></i>
  <span class="now">
    <b>{w ? `${w.temperature}°` : '–'}</b>
    <span>{w?.text ?? (city ? tr('Weather not available') : tr('Choose the city in Nexus Studio'))}</span>
    <span>{city}{w?.max != null && w.min != null ? `, ${w.min}° / ${w.max}°` : ''}</span>
  </span>
</button>
{#if w}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <dialog bind:this={more} aria-label={tr('Weather in {0}', city)} onclick={() => more?.close()} onpointerdown={(e) => e.stopPropagation()}><Forecast {city} now={w} /></dialog>
{/if}

<style>
  .weather { width: 100%; height: 100%; display: flex; align-items: center; justify-content: center; gap: 12px; padding: 6px 10px; }
  .weather > i { font-size: 26px; color: var(--blue); }
  .now { min-width: 0; text-align: left; }
  .now b { font-size: 22px; font-weight: 650; line-height: 1.1; }
  .now span { display: block; font-size: 11px; color: var(--dim); overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  dialog { margin: auto; width: min(420px, 92vw); max-height: 94vh; overflow-y: auto; padding: 18px; border: 1px solid var(--s3); border-radius: 14px; background: var(--sheet); color: var(--tx); }
  dialog::backdrop { background: rgb(0 0 0 / 0.6); }
</style>
