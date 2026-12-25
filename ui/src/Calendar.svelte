<script lang="ts">
  import { locale, tr } from './tr'
  import { clock } from './clock.svelte'

  /** `browse`: with the keys to go through the months. */
  let { browse = false }: { browse?: boolean } = $props()
  /** Months from now. */
  let away = $state(0)
  const first = $derived(new Date(clock.day.getFullYear(), clock.day.getMonth() + away, 1))
  const title = $derived(first.toLocaleDateString(locale, { month: 'long', year: 'numeric' }))
  // Monday = 0
  const blanks = $derived((first.getDay() + 6) % 7)
  const count = $derived(new Date(first.getFullYear(), first.getMonth() + 1, 0).getDate())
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
    <button class="title" onclick={() => (away = 0)} disabled={!away} title={away ? tr('Back to today') : undefined}>{title}</button>
    <button onclick={() => away--} aria-label={tr('Previous month')} title={tr('Previous month')}><i class="fa-solid fa-chevron-left"></i></button>
    <button onclick={() => away++} aria-label={tr('Next month')} title={tr('Next month')}><i class="fa-solid fa-chevron-right"></i></button>
  </header>
{:else}<h2>{title}</h2>{/if}
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div onwheel={(e) => browse && (away += Math.sign(e.deltaY))}>
  {#each names as d, i (i)}<em>{d}</em>{/each}
  {#each { length: blanks }, i (i)}<span></span>{/each}
  {#each { length: count }, i (i)}<span class={{ now: !away && i + 1 === clock.day.getDate() }}>{i + 1}</span>{/each}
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
  .now { background: var(--gold); color: #1b1508; border-radius: 6px; font-weight: 700; }
</style>
