<script lang="ts">
  import { tr } from './tr'
  import Icon from './Icon.svelte'

  let { icon, name, value, unit = '%', part = (value ?? 0) / 100, charging = false }: {
    icon: string
    name: string
    value: number | null
    /** How much to fill the bar, from 0 to 1; `null`: no bar. */
    part?: number | null
    unit?: string
    charging?: boolean
  } = $props()
</script>

<div>
  <span class="icon"><Icon {icon} /></span>
  <span class="name">{name}</span>
  <b>{#if charging}<i class="fa-solid fa-bolt" aria-label={tr('charging')}></i>{/if}{value === null ? '–' : value + unit}</b>
  {#if part !== null}<span class="bar"><i style:transform="scaleX({Math.min(1, part)})"></i></span>{/if}
</div>

<style>
  div { display: grid; grid-template-columns: 20px 1fr auto; gap: 3px 7px; align-items: center; font-size: 12.5px; }
  .icon { font-size: 15px; color: var(--blue); display: grid; place-items: center; }
  .name { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  b { font-variant-numeric: tabular-nums; }
  b i { color: var(--gold); font-size: 10px; margin-right: 4px; }
  .bar { grid-column: 1 / -1; height: 3px; border-radius: 2px; background: var(--s3); overflow: hidden; }
  .bar i { display: block; height: 100%; background: var(--blue); transform-origin: 0 0; }
</style>
