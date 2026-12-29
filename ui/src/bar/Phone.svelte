<!-- What goes to the phone, and where what comes from it is. -->
<script lang="ts">
  import { tr } from '../tr'
  import { api } from '../studio/store.svelte'
  import { act } from './host.svelte'

  let { onclose }: { onclose: () => void } = $props()
  interface Phone { id: string; name: string; here: string | null; takes: boolean }
  let now = $state<{ on: boolean; phones: Phone[] }>()
  let chosen = $state<string>()
  let said = $state('')
  let bad = $state(false)
  const phone = $derived(now?.phones.find((p) => p.id === chosen))

  $effect(() => {
    void api<typeof now>('phone/share').then((n) => {
      now = n
      chosen = (n?.phones.filter((p) => p.takes).at(-1) ?? n?.phones.at(-1))?.id
    }, () => {})
  })
  async function send(what: { copied?: boolean; choose?: boolean }) {
    try {
      const answer = await api<{ said: string | null }>('phone/send', 'POST', { phone: chosen, ...what })
      ;[said, bad] = [answer.said ?? '', false]
    } catch (e) {
      ;[said, bad] = [e instanceof Error ? e.message : String(e), true]
    }
  }
  const studio = () => (onclose(), act({ t: 'studio', page: 'phone' }))
</script>

{#if now}
  {#if !now.on}
    <p>{tr('With “Share between phone and PC” on, in Phone, photos, links and texts go from one to the other.')}</p>
    <button class="line" onclick={studio}><i class="fa-solid fa-gear"></i>{tr('Open the Studio')}</button>
  {:else if !phone}
    <p>{tr('No phone has been approved yet')}</p>
    <button class="line" onclick={studio}><i class="fa-solid fa-gear"></i>{tr('Open the Studio')}</button>
  {:else}
    <header>
      <i class="fa-solid fa-mobile-screen"></i>
      {#if now.phones.length > 1}
        <select bind:value={chosen} aria-label={tr('Phone')}>{#each now.phones as p (p.id)}<option value={p.id}>{p.name}</option>{/each}</select>
      {:else}<h2>{phone.name}</h2>{/if}
      <small>{phone.here ? tr('Connected') : tr('Not connected')}</small>
    </header>
    <button class="line" onclick={() => send({ copied: true })}><i class="fa-solid fa-paste"></i>{tr('Send what I copied')}</button>
    <button class="line" onclick={() => send({ choose: true })}><i class="fa-solid fa-file-arrow-up"></i>{tr('Send files…')}</button>
    <button class="line" onclick={() => (onclose(), api('phone/share', 'POST').catch(() => {}))}><i class="fa-solid fa-folder-open"></i>{tr('What came from the phone')}</button>
    {#if said}<p role="status" class={{ bad }}>{said}</p>{/if}
  {/if}
{/if}

<style>
  header { display: flex; align-items: center; gap: 12px; padding: 8px 10px; }
  header i { color: var(--gold); }
  h2, select { flex: 1; min-width: 0; font-size: 15px; font-weight: 650; }
  select { height: 30px; padding: 0 8px; border-radius: 7px; background: var(--s2); border: 1px solid var(--s3); color: var(--tx); font-family: inherit; }
  small { color: var(--dim); }
  i { width: 16px; text-align: center; }
  .line { display: flex; align-items: center; gap: 10px; width: 100%; height: 34px; padding: 0 10px; border-radius: 7px; text-align: left; }
  .line:hover { background: var(--s2); }
  .line i { color: var(--dim); }
  p { padding: 8px 10px; font-size: 12px; line-height: 1.4; color: var(--dim); }
  p[role] { color: var(--tx); }
  p.bad { color: var(--gold); }
</style>
