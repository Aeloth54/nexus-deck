<script lang="ts">
  import { tr } from '../tr'
  import { groupOf, groups, house, iconOf, refresh, usable, type HomeEntity } from './home.svelte'
  import Modal from './Modal.svelte'

  // `levels`: only what is adjusted with a slider.
  let { onpick, onclose, levels = false, only }: { onpick: (e: HomeEntity) => void; onclose: () => void; levels?: boolean; /** Only the items with such an id. */ only?: RegExp } = $props()
  refresh()
  let query = $state('')
  let group = $state('')
  const all = $derived(house.list.filter((e) => (only ? only.test(e.id) : levels ? e.level !== null : usable(e.id))))
  const present = $derived(groups.filter((g) => all.some((e) => groupOf(e.id) === g)))
  const words = $derived(query.toLowerCase().split(/\s+/).filter(Boolean))
  const shown = $derived(
    all
      .filter((e) => !group || groupOf(e.id)[0] === group)
      .filter((e) => words.every((w) => `${e.name} ${e.area} ${e.id}`.toLowerCase().includes(w)))
      .sort((a, b) => groups.indexOf(groupOf(a.id)) - groups.indexOf(groupOf(b.id)) || a.name.localeCompare(b.name)),
  )
</script>

<Modal title={tr('Choose from the home')} {onclose}>
  <input type="search" placeholder={tr('Search a name or a room')} bind:value={query} aria-label={tr('Search')} />
  <div class="kinds">
    <button aria-pressed={!group} onclick={() => (group = '')}>{tr('All')}</button>
    {#each present as [name] (name)}<button aria-pressed={group === name} onclick={() => (group = name)}>{name}</button>{/each}
  </div>
  <div class="list">
    {#each shown as e (e.id)}
      <button onclick={() => { onpick(e); onclose() }} title={e.id}>
        <i class={iconOf(e.id)} style:color={e.on ? 'var(--gold)' : 'var(--blue)'}></i>
        <span>{e.name}{#if e.area}<small>{e.area}</small>{/if}</span>
        <small class="state">{e.says}</small>
      </button>
    {:else}<p role="status">{house.why || (house.ready ? tr('Nothing with this name.') : tr('Asking Home Assistant…'))}</p>{/each}
  </div>
</Modal>

<style>
  .kinds { display: flex; flex-wrap: wrap; gap: 6px; }
  .kinds button { height: 28px; padding: 0 10px; font-size: 12px; }
  .kinds button[aria-pressed='true'] { color: var(--gold); }
  .list { flex: 1; min-height: 0; overflow-y: auto; display: grid; gap: 2px; align-content: start; }
  .list button { height: 44px; background: none; display: flex; align-items: center; gap: 12px; text-align: left; min-width: 0; }
  .list button:hover { background: var(--s2); }
  .list i { width: 20px; text-align: center; flex: none; }
  .list span { flex: 1; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  small { color: var(--dim); }
  span small { margin-left: 10px; }
  .state { flex: none; max-width: 40%; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
</style>
