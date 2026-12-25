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

  const lost = $state<Record<string, boolean>>({})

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
        {#if lost[p.path]}<i class="fa-solid {p.game ? 'fa-gamepad' : 'fa-window-maximize'}"></i>
        {:else}<img src="/api/programs/icon?path={encodeURIComponent(p.path)}" alt="" loading="lazy" onerror={() => (lost[p.path] = true)} />{/if}
        <span>{p.name}</span>
        <small>{p.exe}{pc.running.includes(p.exe) ? tr(', running') : ''}</small>
      </button>
    {:else}<p role="status">{all ? tr('Nothing with this name.') : tr('Looking for programs…')}</p>{/each}
  </div>
</Modal>

<style>
  .list { overflow-y: auto; display: grid; gap: 2px; align-content: start; }
  .list button { height: 40px; background: none; display: flex; align-items: center; gap: 12px; text-align: left; }
  .list button:hover { background: var(--s2); }
  .list i { width: 22px; text-align: center; color: var(--blue); }
  .list img { width: 22px; height: 22px; object-fit: contain; }
  small { margin-left: auto; color: var(--dim); }
</style>
