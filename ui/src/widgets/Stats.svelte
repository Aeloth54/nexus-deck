<script lang="ts">
  import { pc } from '../link.svelte'
  import Fit from './Fit.svelte'
  import type { Look } from './look'

  let { look, sample }: { look: Look; sample: boolean } = $props()
  const meters = $derived([['CPU', pc.stats.cpu ?? (sample ? 34 : null)], ['GPU', pc.stats.gpu ?? (sample ? 62 : null)], ['RAM', pc.stats.ram ?? (sample ? 48 : null)]] as const)
  const again = $derived([look.style, look.font, look.weight, look.spacing, look.size].join())
  const ROUND = 2 * Math.PI * 42
  const id = $props.id()
</script>

{#if look.style === 'bars'}
  <div class="bars" style:font-size="{(14 * look.size) / 100}px">
    {#each meters as [name, value] (name)}
      <span>{name}</span><u><i style:transform="scaleX({(value ?? 0) / 100})"></i></u><em>{value ?? '–'}%</em>
    {/each}
  </div>
{:else}
  <Fit size={look.size} align={look.align} {again}>
    <div class={['all', look.style]}>
      {#each meters as [name, value] (name)}
        <div class="one">
          {#if look.style === 'rings'}
            <svg viewBox="0 0 100 100" aria-hidden="true">
              <defs><linearGradient id="{id}{name}"><stop stop-color="var(--accent)" /><stop offset="1" stop-color="var(--second)" /></linearGradient></defs>
              <circle cx="50" cy="50" r="42" />
              <circle class="part" cx="50" cy="50" r="42" stroke="url(#{id}{name})" stroke-dasharray={ROUND} stroke-dashoffset={ROUND * (1 - (value ?? 0) / 100)} />
            </svg>
          {/if}
          <b>{value ?? '–'}<small>%</small></b><span>{name}</span>
        </div>
      {/each}
    </div>
  </Fit>
{/if}

<style>
  .bars { height: 100%; display: grid; grid-template-columns: auto 1fr auto; align-items: center; align-content: space-evenly; gap: 0.4em 0.8em; }
  u { height: 0.55em; border-radius: 1em; overflow: hidden; background: color-mix(in srgb, currentcolor 18%, transparent); }
  u i { display: block; height: 100%; border-radius: inherit; background: var(--fade); transform-origin: left; transition: transform 0.4s; }
  em { min-width: 2.6em; font-style: normal; text-align: right; font-variant-numeric: tabular-nums; }
  .all { display: flex; gap: 0.22em; }
  .one { display: grid; justify-items: center; }
  .rings .one { position: relative; width: 1em; height: 1em; place-content: center; }
  .rings b { font-size: 0.27em; }
  .rings span { font-size: 0.125em; margin-top: 0.4em; opacity: 0.8; }
  .numbers { gap: 0.6em; }
  /* Room for 100%. */
  .numbers .one { min-width: 2.3em; }
  .numbers span { font-size: 0.3em; margin-top: 0.4em; color: var(--accent); font-weight: 600; letter-spacing: 0.08em; }
  b { font-weight: inherit; font-variant-numeric: tabular-nums; }
  small { font-size: 0.55em; margin-left: 0.08em; opacity: 0.75; }
  svg { position: absolute; inset: 0; transform: rotate(-90deg); overflow: visible; }
  circle { fill: none; stroke: color-mix(in srgb, currentcolor 18%, transparent); stroke-width: 7; }
  .part { stroke: revert-layer; stroke-linecap: round; transition: stroke-dashoffset 0.4s; }
  @container widget (aspect-ratio < 1) { .all { flex-direction: column; } }
</style>
