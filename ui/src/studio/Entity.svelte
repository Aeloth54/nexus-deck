<script lang="ts">
  import { tr } from '../tr'
  import { house, iconOf, refresh, type HomeEntity } from './home.svelte'
  import HomePicker from './HomePicker.svelte'

  let { value, onpick, levels = false }: { value: string; onpick: (e: HomeEntity) => void; levels?: boolean } = $props()
  refresh()
  let open = $state(false)
  const now = $derived(house.list.find((e) => e.id === value))
</script>

<span class="label">{tr('Which item of the home')}</span>
<button class="pick" onclick={() => (open = true)}>
  {#if value}
    <i class={iconOf(value)}></i>
    <span>{now?.name ?? value}<small>{now ? [now.area, now.says].filter(Boolean).join(', ') : house.ready ? tr('No longer in Home Assistant') : ''}</small></span>
    <small>{tr('Change')}</small>
  {:else}<i class="fa-solid fa-house-signal"></i><span>{tr('Choose from the list…')}</span>{/if}
</button>
{#if house.why}<p>{house.why}</p>{/if}
{#if open}<HomePicker {levels} {onpick} onclose={() => (open = false)} />{/if}

<style>
  .label { color: var(--dim); }
  .pick { width: 100%; height: auto; min-height: 44px; padding: 6px 12px; display: flex; align-items: center; gap: 10px; text-align: left; }
  .pick i { width: 20px; text-align: center; color: var(--blue); flex: none; }
  .pick span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  span small { display: block; }
  small { color: var(--dim); }
</style>
