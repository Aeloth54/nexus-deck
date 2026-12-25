<script lang="ts">
  import { dayName, hours, when, type Event } from './agenda'
  import { clock } from './clock.svelte'
  import { tr } from './tr'

  /** `day`: they are all of that day. Without it each one says its own. `opens`: a tap shows all of it. */
  let { events, day, opens = false }: { events: Event[]; day?: Date; opens?: boolean } = $props()
  const seen = (e: Event) => day ?? new Date(Math.max(e.start, new Date(clock.day).setHours(0, 0, 0, 0)))
  const key = (e: Event) => `${e.start} ${e.calendar} ${e.title}`
  let open = $state('')
</script>

<ul>
  {#each events as e, i (i)}
    {const own = $derived(seen(e))}
    {const wide = $derived(opens && open === key(e))}
    <li class={{ past: !wide && e.end <= clock.now && e.start < clock.now, wide }} style:--c={e.color}>
      {#if opens}<button aria-expanded={wide} onclick={() => (open = wide ? '' : key(e))}>{@render short(e, own)}</button>{:else}{@render short(e, own)}{/if}
      {#if wide}
        <dl>
          <dt><i class="fa-regular fa-clock" aria-label={tr('When')}></i></dt><dd>{when(e)}</dd>
          {#if e.place}<dt><i class="fa-solid fa-location-dot" aria-label={tr('Where')}></i></dt><dd>{e.place}</dd>{/if}
          <dt><i class="fa-regular fa-calendar" aria-label={tr('Calendar')}></i></dt><dd>{e.calendar}</dd>
          {#if e.notes}<dt><i class="fa-solid fa-align-left" aria-label={tr('Notes')}></i></dt><dd class="notes">{e.notes}</dd>{/if}
        </dl>
      {/if}
    </li>
  {/each}
</ul>

{#snippet short(e: Event, own: Date)}
  <b>{e.title || tr('No title')}</b>
  <span>{[day ? '' : dayName(own, clock.day), hours(e, own), e.place].filter(Boolean).join(', ')}</span>
{/snippet}

<style>
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; align-content: start; }
  li { min-width: 0; padding-left: 9px; border-left: 3px solid var(--c); border-radius: 2px; line-height: 1.3; }
  li:has(> button) { padding-left: 3px; }
  button { width: 100%; padding: 3px 6px; border-radius: 6px; text-align: left; }
  button:hover { background: var(--s2); }
  b, span { display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  b { font-size: 13px; font-weight: 600; }
  span { font-size: 11.5px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .wide b { white-space: normal; }
  .wide button span { display: none; }
  dl { display: grid; grid-template-columns: 16px minmax(0, 1fr); gap: 5px 8px; margin: 4px 6px 8px; font-size: 12.5px; line-height: 1.45; }
  dt { color: var(--dim); font-size: 11.5px; line-height: 1.6; }
  dd { margin: 0; overflow-wrap: anywhere; }
  .notes { white-space: pre-line; user-select: text; }
  .past { opacity: 0.5; }
</style>
