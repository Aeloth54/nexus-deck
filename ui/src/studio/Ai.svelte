<!-- What the AI apps of this PC can do with Nexus. -->
<script lang="ts">
  import { locale, tr } from '../tr'
  import Asking from './Asking.svelte'
  import { api, attempt } from './store.svelte'

  let { ai = $bindable() }: { ai: { on: boolean; acts: boolean; edits: boolean } } = $props()
  type State = 'missing' | 'off' | 'on'
  interface Row { id: 'claude' | 'codex' | 'antigravity'; name: string; state: State | null; busy: boolean; why: string }
  /** The apps themselves are asked: it takes a few seconds. */
  let apps = $state<Row[]>([
    { id: 'claude', name: 'Claude Code', state: null, busy: false, why: '' },
    { id: 'codex', name: 'Codex', state: null, busy: false, why: '' },
    { id: 'antigravity', name: 'Antigravity', state: null, busy: false, why: '' },
  ])
  interface Change { id: number; when: number; title: string; undone: boolean; can: boolean }
  let changes = $state<Change[]>([])

  const save = () => attempt(api('ai', 'PUT', ai))
  async function link(row: Row, connect: boolean | null) {
    row.busy = true
    row.why = ''
    try {
      row.state = await api<State>('ai/link', 'POST', { app: row.id, connect })
      if (connect && row.state === 'on' && !ai.on) {
        ai.on = true
        await save()
      }
    } catch (e) {
      row.why = (e as Error).message
      row.state ??= 'off'
    }
    row.busy = false
  }
  $effect(() => apps.forEach((row) => void link(row, null)))

  const read = () => api<Change[]>('ai/changes').then((now) => (changes = now), () => {})
  $effect(() => {
    void read()
    const timer = setInterval(read, 3000)
    return () => clearInterval(timer)
  })
  const undo = (id: number) => attempt(api(`ai/changes/${id}/undo`, 'POST')).then(read)
  const when = (ms: number) => new Date(ms).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })
</script>

<Asking />
<h3>{tr('From the AI apps')}</h3>
<p>{tr('An AI app can see how the PC is and do things for you: “lower Spotify and put Chrome on the left”. What it reads goes to the company of the AI you use, like what you write to it.')}</p>
<div class="rows">
  <label><span><b>{tr('AI apps can look')}</b><small>{tr('Open windows and their titles, volumes, music, how busy the PC is, deck, widgets, calendar, weather, notes, Home Assistant and printers')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={ai.on} onchange={save} /></label>
  <label><span><b>{tr('They can also act')}</b><small>{tr('Open installed apps, move windows, change volumes, music and brightness. Never commands, files or turning off the PC')}</small></span><input class="sw" type="checkbox" role="switch" disabled={!ai.on} bind:checked={ai.acts} onchange={save} /></label>
  <label><span><b>{tr('They can propose changes')}</b><small>{tr('To the deck, the widgets, the wallpapers and Home Assistant. Each time Nexus asks you on the screen, and without your yes nothing changes. Never locks, alarms and gates')}</small></span><input class="sw" type="checkbox" role="switch" disabled={!ai.on} bind:checked={ai.edits} onchange={save} /></label>
</div>
<h3>{tr('Apps')}</h3>
{#each apps as row (row.id)}
  <div class="app">
    <span><b>{row.name}</b><small role="status">
      {#if row.state === null}{tr('One moment…')}
      {:else if row.state === 'missing'}{tr('Its command is not on this PC')}
      {:else if row.state === 'on'}{tr('Connected: it’s there in new conversations')}
      {:else}{tr('Not connected')}{/if}
    </small></span>
    {#if row.state === 'on'}<button disabled={row.busy} onclick={() => link(row, false)}>{row.busy ? tr('One moment…') : tr('Disconnect')}</button>
    {:else if row.state === 'off'}<button class="main" disabled={row.busy} onclick={() => link(row, true)}>{row.busy ? tr('One moment…') : tr('Connect')}</button>{/if}
  </div>
  {#if row.why}<p class="why" role="status">{row.why}</p>{/if}
{/each}
{#if changes.length}
  <h3>{tr('Proposals you said yes to')}</h3>
  {#each changes as c (c.id)}
    <div class="app">
      <span><b class="said">{c.title}</b><small>{when(c.when)}{c.undone ? `, ${tr('undone')}` : ''}</small></span>
      {#if c.can && !c.undone}<button onclick={() => undo(c.id)}>{tr('Undo')}</button>{/if}
    </div>
  {/each}
  <p>{tr('The list starts again when Nexus restarts. The copies of the pages stay in System.')}</p>
{/if}

<style>
  h3 { font-size: 13px; font-weight: 500; color: var(--dim); margin-top: 4px; }
  .app { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 40px; }
  .app span { display: grid; gap: 2px; }
  b { font-weight: 600; }
  .said { font-weight: 500; overflow-wrap: anywhere; }
  small { color: var(--dim); font-size: 13px; }
  .why { color: var(--gold); }
</style>
