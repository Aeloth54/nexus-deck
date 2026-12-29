<!-- The calendars seen on the deck and on the bar: those of Home Assistant and those with a link. -->
<script lang="ts">
  import { tr } from '../tr'
  import { api, attempt } from './store.svelte'

  export interface Connected { id: string; name: string; color: string; home: string | null; site: string | null; link: { state: string; why?: string } }
  let { list, home, read }: { list: Connected[]; /** Whether Home Assistant is connected. */ home: boolean; read: () => Promise<unknown> } = $props()

  type Wanted = { id?: string; name: string; color: string; home?: string; link?: string }
  const colors = ['#6fb4f8', '#dcb86f', '#6fcf97', '#ec7f78', '#b79df0', '#6fd3d0', '#f0a36f', '#e89ac7']
  const fresh = $derived(colors.find((c) => !list.some((x) => x.color === c)) ?? colors[list.length % colors.length])

  let theirs = $state<{ id: string; name: string }[] | null>(null)
  let lost = $state('')
  $effect(() => {
    if (home) api<{ id: string; name: string }[]>('calendars/home').then((all) => ((theirs = all), (lost = '')), (e) => (lost = e.message))
  })
  const others = $derived((theirs ?? []).filter((t) => !list.some((c) => c.home === t.id)))

  let busy = $state(false)
  let why = $state('')
  async function put(all: Wanted[]) {
    busy = true
    why = ''
    const done = await api('calendars', 'PUT', all).then(() => true, (e) => ((why = e.message), false))
    await read()
    busy = false
    return done
  }
  async function again() {
    busy = true
    await attempt(api('calendars', 'POST'))
    await read()
    busy = false
  }
  const kept = (): Wanted[] => list.map(({ id, name, color }) => ({ id, name, color }))
  const change = (id: string, what: Partial<Wanted>) => put(kept().map((c) => (c.id === id ? { ...c, ...what } : c)))

  const guides = {
    google: ['Google', 'fa-brands fa-google', [tr('On the PC open Google Calendar, then its settings.'), tr('On the left choose your calendar and go to “Integrate calendar”.'), tr('Copy the “Secret address in iCal format”.')]],
    outlook: ['Outlook', 'fa-brands fa-microsoft', [tr('Open Outlook on the web, then Settings, Calendar, Shared calendars.'), tr('Under “Publish a calendar” choose yours, with all the details, and publish it.'), tr('Copy the ICS link, not the HTML one.')]],
    apple: ['Apple', 'fa-brands fa-apple', [tr('On iCloud.com or on the iPhone open Calendar and the information of your calendar.'), tr('Turn on “Public calendar” and copy the link.'), tr('Whoever has the link can read that calendar: don’t share it.')]],
    other: [tr('Other'), 'fa-solid fa-link', [tr('Look for a link in iCal format: it often ends with .ics.')]],
  } as const
  let guide = $state<keyof typeof guides>('google')
  let link = $state('')
  let name = $state('')
  async function add(e: SubmitEvent) {
    e.preventDefault()
    if (!link.trim()) return void (why = tr('Missing: {0}', 'link'))
    if (await put([...kept(), { name: name || (guide === 'other' ? '' : guides[guide][0]), color: fresh, link }])) link = name = ''
  }
</script>

{#if list.length}
  <div class="mine">
    {#each list as c (c.id)}
      <div>
        <input type="color" value={c.color} onchange={(e) => change(c.id, { color: e.currentTarget.value })} aria-label={tr('Color of {0}', c.name)} />
        <input class="grow" value={c.name} maxlength="60" onchange={(e) => change(c.id, { name: e.currentTarget.value })} aria-label={tr('Name')} />
        <small>{c.home ? 'Home Assistant' : c.site}</small>
        <button class="quiet" disabled={busy} onclick={() => put(kept().filter((k) => k.id !== c.id))} aria-label={tr('Remove {0}', c.name)} title={tr('Remove {0}', c.name)}><i class="fa-solid fa-xmark"></i></button>
        {#if c.link.state === 'failed'}<p class="why">{c.link.why}</p>{:else if c.link.state === 'connecting'}<p>{tr('Reading it…')}</p>{/if}
      </div>
    {/each}
  </div>
  <p>{tr('The appointments are in the Calendar widget of the deck and under the clock of the bar. They are read again every 10 minutes.')} <button class="quiet" disabled={busy} onclick={again}>{busy ? tr('One moment…') : tr('Read them now')}</button></p>
{:else}<p>{tr('Connect your calendars and your appointments appear in the Calendar widget of the deck and under the clock of the bar. Nexus only reads them.')}</p>{/if}

{#if home}
  <h3>{tr('From Home Assistant')}</h3>
  {#if lost}<p class="why">{lost}</p>
  {:else if theirs}
    <div class="theirs">
      {#each others as t (t.id)}<button disabled={busy} title={t.id} onclick={() => put([...kept(), { name: t.name, color: fresh, home: t.id }])}><i class="fa-solid fa-plus"></i> {t.name}</button>
      {:else}<p>{theirs.length ? tr('They are all connected.') : tr('It has no calendars.')}</p>{/each}
    </div>
  {:else}<p role="status">{tr('One moment…')}</p>{/if}
{/if}

<h3>{tr('With a link')}</h3>
<div class="theirs" role="group" aria-label={tr('With a link')}>
  {#each Object.entries(guides) as [id, [title, icon]] (id)}<button aria-pressed={guide === id} onclick={() => (guide = id as typeof guide)}><i class={icon}></i> {title}</button>{/each}
</div>
<ol>{#each guides[guide][2] as step (step)}<li>{step}</li>{/each}</ol>
<form class="fields" onsubmit={add}>
  <label for="cal-link">Link</label>
  <input id="cal-link" type="password" autocomplete="off" spellcheck="false" bind:value={link} placeholder="https://… .ics" />
  <label for="cal-name">{tr('Name')}</label>
  <input id="cal-name" bind:value={name} maxlength="60" placeholder={guide === 'other' ? tr('Calendar') : guides[guide][0]} />
  <div class="row end"><button class="main" type="submit" disabled={busy}>{busy ? tr('One moment…') : tr('Connect')}</button></div>
</form>
{#if why}<p class="why" role="status">{why}</p>{/if}

<style>
  h3 { font-size: 13px; font-weight: 500; color: var(--dim); margin-top: 4px; }
  .mine { display: grid; gap: 8px; }
  .mine > div { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; }
  .mine input[type='color'] { width: 34px; height: 34px; padding: 3px; flex: none; cursor: pointer; }
  .grow { flex: 1; min-width: 120px; }
  small { color: var(--dim); font-size: 13px; }
  .mine p { flex-basis: 100%; margin-left: 44px; }
  .theirs { display: flex; flex-wrap: wrap; gap: 8px; }
  .theirs i { margin-right: 4px; color: var(--blue); }
  [aria-pressed='true'] { outline: 2px solid var(--gold); outline-offset: -2px; }
  ol { margin: 0; padding-left: 20px; display: grid; gap: 6px; line-height: 1.5; }
  .why { color: var(--gold); }
  .end { margin-top: 4px; }
</style>
