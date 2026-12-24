<script module lang="ts">
  import type { Btn } from './store.svelte'
  export interface Piece { detail: string; button: Partial<Btn> }
  interface Board { title: string; icon: string; groups: { title: string; icon: string; pieces: Piece[] }[] }
</script>

<script lang="ts">
  import { tr } from '../tr'
  import Icon from '../Icon.svelte'
  import Modal from './Modal.svelte'
  import { api, freeName } from './store.svelte'

  let { onpick, onpage, onclose }: {
    onpick: (p: Partial<Btn>) => void
    onpage: (name: string, pieces: Partial<Btn>[]) => void
    onclose: () => void
  } = $props()
  let boards = $state<Board[] | null>(null)
  let why = $state('')
  let open = $state(0)
  let added = $state<Record<string, number>>({})
  api<Board[]>('dashboards').then(
    (b) => {
      boards = b
      // It starts from the richest one.
      const size = b.map((x) => x.groups.reduce((n, g) => n + g.pieces.length, 0))
      open = Math.max(0, size.indexOf(Math.max(...size)))
    },
    (e) => (why = e.message),
  )
  const board = $derived(boards?.[open])
</script>

<Modal title={tr('From the Home Assistant dashboards')} {onclose}>
  {#if boards && boards.length > 1}
    <div class="tabs">
      {#each boards as b, n (n)}<button aria-pressed={n === open} onclick={() => (open = n)}>{#if b.icon}<Icon icon={b.icon} />{/if}{b.title}</button>{/each}
    </div>
  {/if}
  <div class="list">
    {#each board?.groups ?? [] as g, n (n)}
      <div class="row head">
        <h3 class="grow">{g.title}</h3>
        <button class="quiet" onclick={() => { onpage(freeName(g.title), g.pieces.map((p) => p.button)); onclose() }}>{tr('Make it a page')}</button>
      </div>
      <div class="pieces">
        {#each g.pieces as p, i (i)}
          <button onclick={() => { onpick(p.button); added[`${open}/${n}/${i}`] = (added[`${open}/${n}/${i}`] ?? 0) + 1 }}>
            <span class="icon" style:color={p.button.iconColor || 'var(--blue)'}><Icon icon={p.button.icon ?? ''} /></span>
            <span class="text">{p.button.name}<small>{added[`${open}/${n}/${i}`] ? tr('Added') : p.detail}</small></span>
          </button>
        {/each}
      </div>
    {:else}
      <p role="status">{why || (boards ? tr('No dashboard with usable cards. The items are still available with the Home button.') : tr('Reading the dashboards…'))}</p>
    {/each}
  </div>
</Modal>

<style>
  .tabs { display: flex; flex-wrap: wrap; gap: 6px; }
  .tabs button { display: flex; align-items: center; gap: 7px; }
  .tabs button[aria-pressed='true'] { color: var(--gold); }
  .list { flex: 1; min-height: 0; overflow-y: auto; }
  .head { margin: 8px 0 6px; }
  h3 { font-size: 14px; }
  .pieces { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 8px; }
  .pieces button { height: 52px; display: flex; align-items: center; gap: 10px; text-align: left; min-width: 0; }
  .icon { font-size: 20px; flex: none; }
  .text { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  small { display: block; color: var(--dim); overflow: hidden; text-overflow: ellipsis; }
</style>
