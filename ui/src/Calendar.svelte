<script lang="ts">
  import { locale } from './tr'
  import { clock } from './clock.svelte'

  const day = $derived(clock.day)
  const title = $derived(day.toLocaleDateString(locale, { month: 'long', year: 'numeric' }))
  // Monday = 0
  const blanks = $derived((new Date(day.getFullYear(), day.getMonth(), 1).getDay() + 6) % 7)
  const count = $derived(new Date(day.getFullYear(), day.getMonth() + 1, 0).getDate())
  // 1 January 2024 was a Monday.
  const names = [1, 2, 3, 4, 5, 6, 7].map((d) => new Date(2024, 0, d).toLocaleDateString(locale, { weekday: 'narrow' }))
</script>

<h2>{title}</h2>
<div>
  {#each names as d, i (i)}<em>{d}</em>{/each}
  {#each { length: blanks }, i (i)}<span></span>{/each}
  {#each { length: count }, i (i)}<span class={{ now: i + 1 === day.getDate() }}>{i + 1}</span>{/each}
</div>

<style>
  h2 { font-size: 13px; font-weight: 600; align-self: flex-start; text-transform: capitalize; }
  div {
    flex: 1; width: 100%; display: grid; grid-template-columns: repeat(7, 1fr);
    align-items: center; text-align: center; font-size: 12.5px; font-variant-numeric: tabular-nums;
  }
  em { font-style: normal; font-size: 10.5px; color: var(--dim); }
  .now { background: var(--gold); color: #1b1508; border-radius: 6px; font-weight: 700; }
</style>
