<script module lang="ts">
  export interface Program { name: string; exe: string; path: string; game: boolean }
</script>

<script lang="ts">
  import { tr } from '../tr'
  import { pc } from '../link.svelte'
  import Modal from './Modal.svelte'
  import { api, attempt } from './store.svelte'

  let { onpick, onclose }: { onpick: (p: Program) => void; onclose: () => void } = $props()
  let all = $state<Program[] | null>(null)
  let query = $state('')
  attempt(api<Program[]>('programs')).then((p) => (all = p ?? []))
  const shown = $derived((all ?? []).filter((p) => `${p.name} ${p.exe}`.toLowerCase().includes(query.trim().toLowerCase())))

  function pick(p: Program) {
    onpick(p)
    onclose()
  }
  async function file() {
    const path = (await attempt(api<{ path: string | null }>('choose/program', 'POST')))?.path
    if (!path) return
    const file = path.split('\\').at(-1)!
    pick({ name: file.replace(/\.[^.]+$/, ''), exe: file.toLowerCase().endsWith('.exe') ? file.toLowerCase() : '', path, game: false })
  }
</script>

<Modal title={tr('Choose an app')} {onclose}>
  <div class="row">
    <input class="grow" type="search" placeholder={tr('Search')} bind:value={query} aria-label={tr('Search')} />
    <button onclick={file}>{tr('From the PC…')}</button>
  </div>
  <div class="list">
    {#each shown as p, i (i)}
      <button onclick={() => pick(p)}>
        <i class="fa-solid {p.game ? 'fa-gamepad' : 'fa-window-maximize'}"></i><span>{p.name}</span>
        <small>{p.exe}{pc.running.includes(p.exe) ? tr(', running') : ''}</small>
      </button>
    {:else}<p role="status">{all ? tr('Nothing with this name.') : tr('Looking for programs…')}</p>{/each}
  </div>
</Modal>

<style>
  .list { overflow-y: auto; display: grid; gap: 2px; align-content: start; }
  .list button { height: 40px; background: none; display: flex; align-items: center; gap: 12px; text-align: left; }
  .list button:hover { background: var(--s2); }
  .list i { width: 18px; color: var(--blue); }
  small { margin-left: auto; color: var(--dim); }
</style>
