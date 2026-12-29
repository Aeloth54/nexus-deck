<script lang="ts">
  import { locale, tr } from './tr'
  import { marks } from './agenda'
  import { clock } from './clock.svelte'
  import { pc } from './link.svelte'

  /** `browse`: with the keys to go through the months. */
  let { browse = false, picked = $bindable(null) }: { browse?: boolean; /** The chosen day; none is today. */ picked?: Date | null } = $props()
  /** Months from now. */
  let away = $state(0)
  const first = $derived(new Date(clock.day.getFullYear(), clock.day.getMonth() + away, 1))
  const title = $derived(first.toLocaleDateString(locale, { month: 'long', year: 'numeric' }))
  // Monday = 0
  const blanks = $derived((first.getDay() + 6) % 7)
  const count = $derived(new Date(first.getFullYear(), first.getMonth() + 1, 0).getDate())
  const colors = $derived(marks(pc.events, first, count))
  const at = (day: number) => new Date(first.getFullYear(), first.getMonth(), day)
  const chosen = (day: number) => picked?.toDateString() === at(day).toDateString()
  // 1 January 2024 was a Monday.
  const names = [1, 2, 3, 4, 5, 6, 7].map((d) => new Date(2024, 0, d).toLocaleDateString(locale, { weekday: 'narrow' }))

  function keys(e: KeyboardEvent) {
    if (!browse) return
    if (e.key === 'ArrowLeft') away--
    else if (e.key === 'ArrowRight') away++
    else if (e.key === 'PageUp') away -= 12
    else if (e.key === 'PageDown') away += 12
    else if (e.key === 'Home') away = 0
    else return
    e.preventDefault()
  }
</script>

<svelte:window onkeydown={keys} />

{#if browse}
  <header onwheel={(e) => (away += Math.sign(e.deltaY))}>
    <button class="title" onclick={() => ((away = 0), (picked = null))} disabled={!away && !picked} title={away || picked ? tr('Back to today') : undefined}>{title}</button>
    <button onclick={() => away--} aria-label={tr('Previous month')} title={tr('Previous month')}><i class="fa-solid fa-chevron-left"></i></button>
    <button onclick={() => away++} aria-label={tr('Next month')} title={tr('Next month')}><i class="fa-solid fa-chevron-right"></i></button>
  </header>
{:else}<h2>{title}</h2>{/if}
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div onwheel={(e) => browse && (away += Math.sign(e.deltaY))}>
  {#each names as d, i (i)}<em>{d}</em>{/each}
  {#each { length: blanks }, i (i)}<span></span>{/each}
  {#each { length: count }, i (i)}
    {const look = $derived({ now: !away && i + 1 === clock.day.getDate(), chosen: chosen(i + 1) })}
    {#snippet day()}{i + 1}{#if colors[i].length}<u>{#each colors[i] as c (c)}<i style:background={c}></i>{/each}</u>{/if}{/snippet}
    {#if browse && pc.events.length}<button class={look} aria-pressed={look.chosen} onclick={() => (picked = at(i + 1))}>{@render day()}</button>
    {:else}<span class={look}>{@render day()}</span>{/if}
  {/each}
</div>

<style>
  h2, .title { font-size: 13px; font-weight: 600; text-transform: capitalize; }
  h2 { align-self: flex-start; }
  header { display: flex; align-items: center; gap: 2px; }
  header button { width: 30px; height: 30px; border-radius: 7px; }
  header button:hover:enabled { background: var(--s2); }
  header .title { width: auto; margin: 0 auto 0 -8px; padding: 0 8px; color: inherit; opacity: 1; }
  div {
    flex: 1; width: 100%; display: grid; grid-template-columns: repeat(7, 1fr);
    align-items: center; text-align: center; font-size: 12.5px; font-variant-numeric: tabular-nums;
  }
  em { font-style: normal; font-size: 10.5px; color: var(--dim); }
  div > :is(span, button) { position: relative; }
  div > button { align-self: stretch; border-radius: 6px; }
  div > button:hover { background: var(--s2); }
  .chosen { box-shadow: inset 0 0 0 1.5px var(--blue); }
  u { position: absolute; left: 0; right: 0; bottom: 1px; display: flex; justify-content: center; gap: 2px; text-decoration: none; }
  span u { bottom: -4px; }
  u i { width: 4px; height: 4px; border-radius: 50%; }
  button.now u i { outline: 1px solid var(--ink); }
  div > .now, div > .now:hover { background: var(--gold); color: var(--ink); border-radius: 6px; font-weight: 700; }
</style>
