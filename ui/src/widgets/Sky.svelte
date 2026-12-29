<!-- The weather of the city of Nexus. -->
<script lang="ts">
  import { dayName } from '../agenda'
  import { clock } from '../clock.svelte'
  import { pc, type Weather } from '../link.svelte'
  import { tr } from '../tr'
  import Fit from './Fit.svelte'
  import type { Look } from './look'

  let { look, sample }: { look: Look; sample: boolean } = $props()
  const iso = (after: number) => new Date(Date.now() + after * 86_400_000).toLocaleDateString('sv')
  const [sun, cloud] = ['fa-solid fa-sun', 'fa-solid fa-cloud-sun']
  /** To choose a look before there's a city. */
  const example: Weather = {
    temperature: 21, text: tr('Clear'), icon: sun, min: 14, max: 24,
    hours: [10, 12, 14, 16, 18, 20].map((h, i) => ({ time: `${h}:00`, temperature: 19 + (i % 4), icon: i % 2 ? cloud : sun, rain: 0 })),
    days: [0, 1, 2, 3, 4].map((d) => ({ date: iso(d), text: '', icon: d % 2 ? cloud : sun, min: 13 + d, max: 23 + (d % 3), rain: 0 })),
  }
  const now = $derived(pc.weather[pc.city] ?? (sample ? example : null))
  const again = $derived([look.style, look.font, look.weight, look.spacing, look.size, look.date, now?.temperature, now?.text, pc.city].join())
  const date = (text: string) => { const [y, m, d] = text.split('-').map(Number); return new Date(y, m - 1, d) }
</script>

{#if !now}<p>{pc.city ? tr('Weather not available') : tr('Choose the city in Nexus Studio')}</p>
{:else if look.style === 'now'}
  <Fit size={look.size} align={look.align} {again}>
    <div class="now"><i class={now.icon}></i><b>{now.temperature}°</b><span>{now.text}<small>{pc.city}</small></span></div>
  </Fit>
{:else}
  <div class={['all', look.style]} style:font-size="{(14 * look.size) / 100}px">
    <div class="top"><i class={now.icon}></i><b>{now.temperature}°</b><span>{now.text}</span></div>
    <!-- What has no room wraps out of sight. -->
    <div class="list">
      {#if look.style === 'hours'}
        {#each now.hours as h (h.time)}<div><small>{h.time}</small><i class={h.icon}></i><b>{h.temperature}°</b></div>{/each}
      {:else}
        {#each now.days as d (d.date)}<div><span>{dayName(date(d.date), clock.day)}</span><i class={d.icon}></i><small>{d.min}°</small><b>{d.max}°</b></div>{/each}
      {/if}
    </div>
  </div>
{/if}

<style>
  p { font-size: 15px; font-weight: 500; }
  i { color: var(--accent); }
  b { font-weight: inherit; font-variant-numeric: tabular-nums; }
  small { color: var(--dim); }
  .now { display: flex; align-items: center; gap: 0.3em; }
  .now i { font-size: 0.75em; }
  .now span { display: grid; gap: 0.35em; font-size: 0.27em; font-weight: 500; text-align: left; }
  .all { height: 100%; display: flex; flex-direction: column; gap: 0.6em; }
  .top { flex: none; display: flex; align-items: center; gap: 0.5em; font-size: 1.7em; }
  .top span { font-size: 0.55em; font-weight: 500; color: var(--dim); overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .list { flex: 1; min-height: 0; display: flex; flex-wrap: wrap; overflow: hidden; font-weight: 500; }
  .hours .list div { flex: 1 0 3.2em; height: 100%; display: grid; justify-items: center; align-content: center; gap: 0.4em; }
  .days .list { flex-direction: column; }
  .days .list div { flex: 1 0 1.9em; max-height: 2.6em; width: 100%; display: grid; grid-template-columns: 1fr 1.6em 2.2em 2.2em; align-items: center; gap: 0.4em; text-align: right; }
  .days span { text-align: left; text-transform: capitalize; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
</style>
