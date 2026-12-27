<!-- What the AI apps of this PC can do with Nexus. -->
<script lang="ts">
  import { tr } from '../tr'
  import { api, attempt } from './store.svelte'

  let { ai = $bindable() }: { ai: { on: boolean; acts: boolean } } = $props()
  type State = 'missing' | 'off' | 'on'
  /** Claude Code itself is asked: it takes a few seconds. */
  let claude = $state<State | null>(null)
  let busy = $state(false)
  let why = $state('')

  const save = () => attempt(api('ai', 'PUT', ai))
  async function link(connect: boolean | null) {
    busy = true
    why = ''
    try {
      claude = await api<State>('ai/link', 'POST', { connect })
      if (connect && claude === 'on' && !ai.on) {
        ai.on = true
        await save()
      }
    } catch (e) {
      why = (e as Error).message
      claude ??= 'off'
    }
    busy = false
  }
  $effect(() => void link(null))
</script>

<p>{tr('Claude can see how the PC is and do things for you: “lower Spotify and put Chrome on the left”. What it reads goes to the company of the AI you use, like what you write to it.')}</p>
<div class="rows">
  <label><span><b>{tr('AI apps can look')}</b><small>{tr('Open windows and their titles, volumes, music, how busy the PC is, deck, calendar, weather, notes, Home Assistant and printers')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={ai.on} onchange={save} /></label>
  <label><span><b>{tr('They can also act')}</b><small>{tr('Open installed apps, move windows, change volumes, music and brightness. Never commands, files or turning off the PC')}</small></span><input class="sw" type="checkbox" role="switch" disabled={!ai.on} bind:checked={ai.acts} onchange={save} /></label>
</div>
<h3>{tr('Apps')}</h3>
<div class="app">
  <span><b>Claude Code</b><small role="status">
    {#if claude === null}{tr('One moment…')}
    {:else if claude === 'missing'}{tr('It’s not on this PC')}
    {:else if claude === 'on'}{tr('Connected: it’s there in new conversations')}
    {:else}{tr('Not connected')}{/if}
  </small></span>
  {#if claude === 'on'}<button disabled={busy} onclick={() => link(false)}>{busy ? tr('One moment…') : tr('Disconnect')}</button>
  {:else if claude === 'off'}<button class="main" disabled={busy} onclick={() => link(true)}>{busy ? tr('One moment…') : tr('Connect')}</button>{/if}
</div>
{#if why}<p class="why" role="status">{why}</p>{/if}

<style>
  h3 { font-size: 13px; font-weight: 500; color: var(--dim); margin-top: 4px; }
  .app { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .app span { display: grid; gap: 2px; }
  b { font-weight: 600; }
  small { color: var(--dim); font-size: 13px; }
  .why { color: var(--gold); }
</style>
