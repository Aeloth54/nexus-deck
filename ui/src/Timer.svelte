<script lang="ts">
  import { tr } from './tr'
  // Timer and stopwatch live on the phone: they go on even if the PC disconnects.
  import { clock } from './clock.svelte'
  import type { Item } from './link.svelte'

  let { item, id }: { item: Item; id: string } = $props()
  const down = $derived(item.kind === 'timer')
  const total = $derived((Number(item.target) || 5) * 60_000)

  /** `since`: since when it's running. `kept`: how much had already passed. */
  interface Run { since: number | null; kept: number }
  const key = $derived(`nexus-timer ${id}`)
  function saved(): Run {
    try {
      const run = JSON.parse(localStorage.getItem(key) ?? '') as Run
      if (typeof run.kept === 'number') return run
    } catch {
      // Never used.
    }
    return { since: null, kept: 0 }
  }
  let run = $state<Run>(saved())
  const passed = $derived(run.kept + (run.since === null ? 0 : Math.max(0, clock.now - run.since)))
  const over = $derived(down && passed >= total)
  const shown = $derived.by(() => {
    const s = down ? Math.ceil(Math.max(0, total - passed) / 1000) : Math.floor(passed / 1000)
    const two = (n: number) => String(n).padStart(2, '0')
    return s < 3600 ? `${two(Math.floor(s / 60))}:${two(s % 60)}` : `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`
  })

  function set(next: Run) {
    run = next
    localStorage.setItem(key, JSON.stringify(next))
  }
  function toggle() {
    if (over) return set({ since: null, kept: 0 })
    const now = Date.now()
    set(run.since === null ? { since: now, kept: run.kept } : { since: null, kept: run.kept + now - run.since })
  }
  $effect(() => {
    if (over) navigator.vibrate?.([300, 150, 300, 150, 300])
  })
</script>

<div class={['timer', { over }]}>
  <button onclick={toggle} aria-label="{down ? 'Timer' : tr('Stopwatch')} {shown}, {over ? tr('reset') : run.since === null ? tr('start') : tr('pause')}">
    <i class="fa-solid {over ? 'fa-bell' : run.since === null ? 'fa-play' : 'fa-pause'}"></i>
    <b>{over ? tr('Time’s up') : shown}</b>
  </button>
  {#if passed > 0 && !over}
    <button class="reset" onclick={() => set({ since: null, kept: 0 })} aria-label={tr('Reset')}><i class="fa-solid fa-rotate-left"></i></button>
  {/if}
</div>

<style>
  .timer { height: 100%; display: flex; }
  button { flex: 1; min-width: 0; display: flex; align-items: center; justify-content: center; gap: 10px; }
  button:active { background: var(--s2); }
  i { color: var(--blue); }
  b { font-size: 20px; font-weight: 650; font-variant-numeric: tabular-nums; }
  .reset { flex: 0 0 40px; }
  .reset i { color: var(--dim); }
  .over i, .over b { color: var(--gold); }
  .over b { font-size: 15px; }
</style>
