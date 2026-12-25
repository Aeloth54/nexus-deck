<script lang="ts">
  import { dayName, hours, type Event } from './agenda'
  import { clock } from './clock.svelte'
  import { tr } from './tr'

  /** `day`: they are all of that day. Without it each one says its own. */
  let { events, day }: { events: Event[]; day?: Date } = $props()
  const seen = (e: Event) => day ?? new Date(Math.max(e.start, new Date(clock.day).setHours(0, 0, 0, 0)))
</script>

<ul>
  {#each events as e, i (i)}
    {const own = $derived(seen(e))}
    <li class={{ past: e.end <= clock.now && e.start < clock.now }} style:--c={e.color} title="{e.title}{e.place ? `\n${e.place}` : ''}">
      <b>{e.title || tr('No title')}</b>
      <span>{[day ? '' : dayName(own, clock.day), hours(e, own), e.place].filter(Boolean).join(', ')}</span>
    </li>
  {/each}
</ul>

<style>
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; align-content: start; }
  li { min-width: 0; padding-left: 9px; border-left: 3px solid var(--c); border-radius: 2px; line-height: 1.3; }
  b, span { display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  b { font-size: 13px; font-weight: 600; }
  span { font-size: 11.5px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .past { opacity: 0.5; }
</style>
