<!-- A month to go through, and the appointments of the chosen day. -->
<script lang="ts">
  import { coming, dayName, onDay } from './agenda'
  import Calendar from './Calendar.svelte'
  import { clock } from './clock.svelte'
  import Events from './Events.svelte'
  import { pc } from './link.svelte'
  import { tr } from './tr'

  /** On the deck: as tall as its place, with the list next to the month. */
  let { wide = false }: { wide?: boolean } = $props()
  let picked = $state<Date | null>(null)
  const day = $derived(picked ?? clock.day)
  const list = $derived(onDay(pc.events, day))
  const today = $derived(day.toDateString() === clock.day.toDateString())
  /** Once today is over, or empty, what comes next. */
  const later = $derived(today ? coming(pc.events, clock.now).filter((e) => !list.includes(e)).slice(0, list.length ? 3 : 5) : [])
</script>

<div class={['agenda', { wide }]}>
  <div class="month"><Calendar browse bind:picked /></div>
  {#if pc.events.length}
    <div class="list">
      <h3>{dayName(day, clock.day)}</h3>
      {#if list.length}<Events events={list} {day} opens />{:else}<p>{tr('Nothing planned')}</p>{/if}
      {#if later.length}
        <h3>{tr('Coming up')}</h3>
        <Events events={later} opens />
      {/if}
    </div>
  {/if}
</div>

<style>
  .agenda { display: flex; flex-direction: column; gap: 12px; min-height: 0; }
  .month { flex: none; height: 244px; display: flex; flex-direction: column; gap: 8px; }
  .list { flex: 1; min-height: 0; max-height: 300px; overflow-y: auto; scrollbar-width: none; display: grid; gap: 7px; align-content: start; }
  h3 { font-size: 12px; font-weight: 500; color: var(--dim); }
  h3::first-letter { text-transform: uppercase; }
  h3:not(:first-child) { margin-top: 6px; }
  p { font-size: 13px; }
  .wide { height: 100%; }
  .wide .list { max-height: none; }
  @media (orientation: landscape) {
    .wide { flex-direction: row; gap: 20px; }
    .wide .month { flex: 1; height: auto; }
  }
</style>
