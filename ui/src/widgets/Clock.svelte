<script lang="ts">
  import { clock } from '../clock.svelte'
  import { locale } from '../tr'
  import Fit from './Fit.svelte'
  import type { Look } from './look'

  let { look }: { look: Look } = $props()
  const parts = $derived(clock.time.split(':').map(Number))
  const hour = $derived(look.twelve ? String(parts[0] % 12 || 12) : String(parts[0]).padStart(2, '0'))
  const minute = $derived(String(parts[1]).padStart(2, '0'))
  const noon = $derived(look.twelve ? (parts[0] < 12 ? 'AM' : 'PM') : '')
  const secs = $derived(look.seconds ? clock.secs || '00' : '')
  const say = (how: Intl.DateTimeFormatOptions) => {
    const text = clock.day.toLocaleDateString(locale, how)
    return text[0].toUpperCase() + text.slice(1)
  }
  const weekday = $derived(say({ weekday: 'long' }))
  const long = $derived(say({ day: 'numeric', month: 'long' }))
  const again = $derived([look.style, look.font, look.weight, look.spacing, look.date, look.size, hour.length, noon, !!secs, weekday, long].join())
  const turn = $derived({ hour: parts[0] * 30 + parts[1] / 2, minute: parts[1] * 6, second: Number(secs) * 6 })
</script>

{#snippet digits(text: string)}{#each text as digit, i (i)}<i>{digit}</i>{/each}{/snippet}
{#snippet time()}<span class="time">{@render digits(hour)}<s>:</s>{@render digits(minute)}{#if secs}<small>{@render digits(secs)}</small>{/if}{#if noon}<small>{noon}</small>{/if}</span>{/snippet}

<Fit size={look.size} align={look.align} {again}>
  <div class={[look.style, look.align]}>
    {#if look.style === 'side'}
      {@render time()}{#if look.date}<span class="beside"><b>{weekday}</b>{long}</span>{/if}
    {:else if look.style === 'stack'}
      <span class="time">{@render digits(hour)}</span><span class="time two">{@render digits(minute)}{#if secs}<small>{@render digits(secs)}</small>{/if}{#if noon}<small>{noon}</small>{/if}</span>
      {#if look.date}<span class="date">{say({ weekday: 'short', day: 'numeric', month: 'short' })}</span>{/if}
    {:else if look.style === 'day'}
      <b class="name">{weekday}</b>
      {#if look.date}<span class="date">{long} {clock.day.getFullYear()}</span>{/if}
      <span class="small">{@render time()}</span>
    {:else if look.style === 'analog'}
      <svg viewBox="-50 -50 100 100" role="img" aria-label={clock.time}>
        {#each { length: 12 } as _, i (i)}<line class={{ mark: true, main: i % 3 === 0 }} y1="-46" y2={i % 3 ? -42 : -38} transform="rotate({i * 30})" />{/each}
        <line class="hand hour" y1="5" y2="-24" transform="rotate({turn.hour})" />
        <line class="hand" y1="6" y2="-37" transform="rotate({turn.minute})" />
        {#if secs}<line class="second" y1="9" y2="-40" transform="rotate({turn.second})" />{/if}
        <circle r="3" />
      </svg>
      {#if look.date}<span class="date">{say({ weekday: 'long', day: 'numeric' })}</span>{/if}
    {:else}
      {@render time()}{#if look.date}<span class="date">{say({ weekday: 'long', day: 'numeric', month: 'long' })}</span>{/if}
    {/if}
  </div>
</Fit>

<style>
  div { display: flex; flex-direction: column; align-items: center; white-space: nowrap; }
  .left { align-items: flex-start; }
  .right { align-items: flex-end; }
  /* Every digit as wide as a zero: nothing moves when the time changes. */
  i { display: inline-block; width: 1ch; font-style: normal; text-align: center; }
  s { text-decoration: none; margin: 0 0.02em; position: relative; top: -0.06em; }
  small { font-size: 0.36em; margin-left: 0.4em; color: var(--accent); letter-spacing: 0; }
  .time { line-height: 0.86; padding: 0.04em 0; }
  .date { font-size: 0.22em; margin-top: 0.75em; font-weight: max(400, var(--weight)); letter-spacing: 0.01em; opacity: 0.88; }
  .side { flex-direction: row; align-items: center; }
  .beside { display: grid; gap: 0.3em; font-size: 0.27em; margin-left: 0.9em; padding-left: 0.9em; border-left: 0.09em solid var(--accent); font-weight: max(400, var(--weight)); letter-spacing: 0; text-align: left; }
  .beside b { font-weight: 700; }
  .stack .time { line-height: 0.82; }
  .stack .two { margin-top: 0.07em; color: transparent; background: var(--fade); background-clip: text; text-shadow: none; }
  .name { background: var(--fade); background-clip: text; color: transparent; text-shadow: none; text-transform: uppercase; letter-spacing: 0.08em; margin-right: -0.08em; line-height: 1.1; }
  .day .date { font-size: 0.32em; margin-top: 0.3em; }
  .small { font-size: 0.42em; margin-top: 0.55em; }
  svg { width: 1em; height: 1em; overflow: visible; }
  .analog .date { font-size: 0.095em; margin-top: 0.7em; }
  line { stroke: currentcolor; stroke-width: 2.6; stroke-linecap: round; }
  .mark { stroke-width: 1; opacity: 0.55; }
  .main { stroke-width: 1.8; opacity: 1; }
  .hour { stroke-width: 4; }
  .second { stroke: var(--accent); stroke-width: 1.2; }
  circle { fill: var(--accent); }
</style>
