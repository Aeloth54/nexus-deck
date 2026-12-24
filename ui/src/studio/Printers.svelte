<script lang="ts">
  import { pc } from '../link.svelte'
  import { tr } from '../tr'
  import { api } from './store.svelte'

  let { value, onpick }: { value: string; onpick: (address: string, name?: string) => void } = $props()
  interface Found { name: string; address: string }
  let found = $state<Found[] | null>(null)
  let busy = $state(false)
  let why = $state('')
  async function search() {
    busy = true
    why = ''
    try {
      found = await api<Found[]>('printers')
      // Only one, and none chosen yet: it's that one.
      if (found.length === 1 && !value) onpick(found[0].address, found[0].name)
    } catch (e) {
      why = (e as Error).message
    }
    busy = false
  }
  // A new widget looks for the printer by itself.
  $effect(() => {
    if (!value && found === null && !busy && !why) search()
  })
  const now = $derived(pc.printers[value])
</script>

<label for="what">{tr('Printer address')}</label>
<input id="what" {value} placeholder="192.168.1.30" spellcheck="false" onchange={(e) => onpick(e.currentTarget.value.trim())} />
{#each found ?? [] as f (f.address)}
  <button class="full" aria-pressed={f.address === value} onclick={() => onpick(f.address, f.name)}>{f.name} <small>{f.address}</small></button>
{/each}
<button class="full" disabled={busy} onclick={search}><i class="fa-solid fa-magnifying-glass"></i> {busy ? tr('Looking…') : tr('Look on the network')}</button>
<div role="status">
  {#if why}<p>{why}</p>
  {:else if found && !found.length}<p>{tr('No printer found. Turn it on and try again, or write its address.')}</p>{/if}
  {#if value && now?.phase === 'off'}<p>{tr('The printer is not responding: is it on?')}</p>
  {:else if now?.phase === 'denied'}<p>{tr('Moonraker refuses this PC: add its address to trusted_clients in moonraker.conf.')}</p>{/if}
</div>
<p>{tr('For printers with Klipper. Nexus only reads the state: it never sends commands.')}</p>

<style>
  small { color: var(--dim); }
  [aria-pressed='true'] { outline: 2px solid var(--gold); }
  [role='status'] { display: grid; gap: 8px; }
  [role='status']:empty { display: none; }
</style>
