<!-- The weather now, in the next hours and in the next days. -->
<script lang="ts">
  import type { Weather } from './link.svelte'
  import { dayName } from './agenda'
  import { clock } from './clock.svelte'
  import { tr } from './tr'

  let { city, now }: { city: string; now: Weather } = $props()
  const date = (text: string) => { const [y, m, d] = text.split('-').map(Number); return new Date(y, m - 1, d) }
  /** The days share one scale, so that they can be compared. */
  const low = $derived(Math.min(...now.days.map((d) => d.min)))
  const span = $derived(Math.max(1, Math.max(...now.days.map((d) => d.max)) - low))
</script>

<header>
  <i class={now.icon}></i>
  <div><b>{now.temperature}°</b> <span>{now.text}</span><small>{city}</small></div>
</header>
<div class="hours">
  {#each now.hours as h (h.time)}
    <span><small>{h.time}</small><i class={h.icon}></i><b>{h.temperature}°</b><em>{h.rain ? `${h.rain}%` : ''}</em></span>
  {/each}
</div>
<div class="days">
  {#each now.days as d (d.date)}
    <div title={d.text}>
      <span class="name">{dayName(date(d.date), clock.day)}</span><i class={d.icon}></i><em>{d.rain ? `${d.rain}%` : ''}</em>
      <small>{d.min}°</small><u><i style:left="{((d.min - low) / span) * 100}%" style:right="{100 - ((d.max - low) / span) * 100}%"></i></u><b>{d.max}°</b>
    </div>
  {/each}
</div>
<p>{tr('Data from open-meteo.com')}</p>

<style>
  i { color: var(--blue); }
  header { display: flex; align-items: center; gap: 14px; }
  header > i { font-size: 34px; }
  header b { font-size: 24px; font-weight: 650; }
  small { display: block; font-size: 12px; color: var(--dim); }
  b { font-weight: 600; font-variant-numeric: tabular-nums; }
  em { font-style: normal; font-size: 11px; color: var(--blue); font-variant-numeric: tabular-nums; }
  .hours { display: flex; justify-content: space-between; margin: 14px 0; padding: 10px 0; border-block: 1px solid var(--s3); }
  .hours span { display: grid; justify-items: center; gap: 5px; }
  .hours em { height: 13px; }
  .days { display: grid; gap: 4px; }
  .days div { height: 26px; display: grid; grid-template-columns: 82px 20px 34px 28px 1fr 28px; align-items: center; gap: 6px; }
  .days :is(small, b) { text-align: right; }
  .name { text-transform: capitalize; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .days em { text-align: right; }
  u { position: relative; height: 4px; border-radius: 2px; background: var(--s3); }
  u i { position: absolute; inset-block: 0; border-radius: 2px; background: var(--gold); }
  p { margin-top: 10px; font-size: 11px; color: var(--dim); }
</style>
