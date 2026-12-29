<script lang="ts">
  import { tr } from './tr'
  import './studio/studio.css'
  import { answerPhone, connect, pc } from './link.svelte'
  import BarView from './studio/BarView.svelte'
  import Audio from './studio/Audio.svelte'
  import Games from './studio/Games.svelte'
  import { fieldMenu, openMenu, writable } from './studio/context.svelte'
  import Menu from './studio/Menu.svelte'
  import Links from './studio/Links.svelte'
  import Pages from './studio/Pages.svelte'
  import Phone from './studio/Phone.svelte'
  import { place } from './studio/place.svelte'
  import Reading from './studio/Reading.svelte'
  import Scenes from './studio/Scenes.svelte'
  import Screens from './studio/Screens.svelte'
  import { api, attempt, load, redo, refresh, studio, undo } from './studio/store.svelte'
  import System from './studio/System.svelte'
  import Themes from './studio/Themes.svelte'
  import Tools from './studio/Tools.svelte'
  import Welcome from './studio/Welcome.svelte'
  import Widgets from './studio/Widgets.svelte'

  connect(true)
  const start = () => load().catch((e) => (studio.why = e.message))
  start()

  const views = [
    ['pages', tr('Pages'), 'fa-table-cells-large', Pages],
    ['phone', tr('Phone'), 'fa-mobile-screen', Phone],
    ['bar', tr('Bar'), 'fa-window-maximize', BarView],
    ['widgets', tr('Widgets'), 'fa-shapes', Widgets],
    ['screens', tr('Screens'), 'fa-display', Screens],
    ['audio', tr('Audio and faders'), 'fa-sliders', Audio],
    ['scenes', tr('Scenes'), 'fa-clapperboard', Scenes],
    ['tools', tr('Tools'), 'fa-toolbox', Tools],
    ['games', tr('Games and apps'), 'fa-gamepad', Games],
    ['links', tr('Connections'), 'fa-link', Links],
    ['themes', tr('Themes'), 'fa-palette', Themes],
    ['system', tr('System'), 'fa-gear', System],
  ] as const
  const groups = [[tr('Phone'), views.slice(0, 2)], ['PC', views.slice(2, 8)], ['Nexus', views.slice(8)]] as const
  const at = $derived(place.page || 'pages')
  const View = $derived((views.find(([id]) => id === at) ?? views[0])[3])

  // --- The first time there's nothing yet: neither a button nor a phone
  let welcomed = $state(localStorage.getItem('welcomed') === '1')
  function leave() {
    welcomed = true
    localStorage.setItem('welcomed', '1')
  }
  const started = $derived(!!studio.config && Object.values(studio.config.pages).some((p) => p.buttons.some((b) => b)))
  let phones = $state<number | null>(null)
  $effect(() => {
    if (welcomed || !studio.config) return
    if (started) leave()
    else if (phones === null) api<{ phones: unknown[] }>('system').then((s) => (phones = s.phones.length), () => (phones = 1))
  })
  const first = $derived(!welcomed && !started && phones === 0 && at === 'pages')

  function key(e: KeyboardEvent) {
    if (!e.ctrlKey || writable(e.target)) return
    const k = e.key.toLowerCase()
    if (k === 'z' && !e.shiftKey) undo()
    else if (k === 'y' || (k === 'z' && e.shiftKey)) redo()
    else return
    e.preventDefault()
  }
  /** Where nobody has a menu of their own. */
  function context(e: MouseEvent) {
    const field = writable(e.target)
    if (field) return fieldMenu(e, field)
    if ((e.target as Element).closest('dialog')) return e.preventDefault()
    openMenu(e, [
      { icon: 'fa-solid fa-rotate-left', name: tr('Undo'), keys: 'Ctrl+Z', off: !studio.undo, run: undo },
      { icon: 'fa-solid fa-rotate-right', name: tr('Redo'), keys: 'Ctrl+Y', off: !studio.redo, run: redo },
    ])
  }
  /** The Studio is a program: no new tabs, going back or reloading. */
  function mouse(e: MouseEvent) {
    const link = (e.target as Element).closest?.('a')
    if (e.button > 2 || (link && (e.button === 1 || e.ctrlKey || e.shiftKey))) e.preventDefault()
  }
  const saving = { saved: tr('Saved'), waiting: tr('Saving…'), failed: tr('Not saved') }
</script>

<svelte:window oncontextmenu={context} onmouseup={mouse} onclick={mouse} onauxclick={mouse} onkeydown={key} onfocus={refresh} onhashchange={place.read} />

<div class="studio">
  <nav>
    {#each groups as [title, inside] (title)}
      <b>{title}</b>
      {#each inside as [id, name, icon] (id)}
        <a href="#{id}" draggable="false" aria-current={at === id ? 'page' : undefined}><i class="fa-solid {icon}"></i>{name}</a>
      {/each}
    {/each}
    <div class="end">
      <button onclick={undo} disabled={!studio.undo} aria-label={tr('Undo')}><i class="fa-solid fa-rotate-left"></i></button>
      <button onclick={redo} disabled={!studio.redo} aria-label={tr('Redo')}><i class="fa-solid fa-rotate-right"></i></button>
      <button onclick={() => attempt(api('guide', 'POST', { page: at }))} aria-label={tr('The guide of this page')} title={tr('The guide of this page, in the browser')}><i class="fa-solid fa-circle-question"></i></button>
      <span role="status">{pc.status === 'ready' ? saving[studio.saving] : tr('Not connected')}</span>
    </div>
  </nav>
  <main class={{ stale: pc.status !== 'ready' }}>
    {#if pc.requests.length}
      <div class="phones">
        {#each pc.requests as r (r.id)}
          <div class="phone" role="alert">
            <b>{r.code}</b>
            <p class="grow"><strong>{tr('A phone wants to use Nexus.')}</strong> {tr('Allow it only if it shows the same code. Address:')} {r.ip}</p>
            <button class="main" onclick={() => answerPhone(r.id, true)}>{tr('Allow')}</button>
            <button onclick={() => answerPhone(r.id, false)}>{tr('Deny')}</button>
          </div>
        {/each}
      </div>
    {/if}
    <div class="view">
      {#if pc.status === 'denied'}<section><p>{tr('This page opens only on the PC where Nexus runs.')}</p></section>
      {:else if first}<Welcome onleave={leave} />
      {:else if studio.config}<View />
      {:else}<section><Reading text={tr('Connecting to Nexus…')} why={studio.why} again={start} /></section>{/if}
    </div>
  </main>
</div>
<div class={['toast', { show: pc.toast }]} role="status">{pc.toast}</div>
<Menu />

<style>
  .studio { height: 100%; display: grid; grid-template-columns: 196px minmax(0, 1fr); }
  nav { background: var(--s1); padding: 10px; display: flex; flex-direction: column; gap: 2px; overflow-y: auto; }
  nav b { padding: 12px 12px 4px; font-size: 12px; font-weight: 500; color: var(--dim); }
  nav b:first-child { padding-top: 4px; }
  a { flex: none; height: 36px; padding: 0 12px; display: flex; align-items: center; gap: 12px; border-radius: 7px; color: var(--dim); text-decoration: none; font-weight: 500; }
  a:hover { color: var(--tx); }
  a[aria-current] { background: var(--s2); color: var(--gold); }
  a i { width: 18px; text-align: center; }
  .end { margin-top: auto; padding-top: 12px; display: flex; align-items: center; gap: 4px; color: var(--dim); font-size: 12px; }
  .end button { width: 34px; padding: 0; background: none; }
  .end span { margin-left: 4px; }
  main { min-width: 0; height: 100vh; display: flex; flex-direction: column; }
  .stale { opacity: 0.5; }
  .view { flex: 1; min-height: 0; }
  .phones { padding: 12px 20px 0; display: grid; gap: 8px; }
  .phone { display: flex; align-items: center; gap: 16px; padding: 14px 16px; background: var(--s2); border-radius: var(--r); }
  .phone strong { color: var(--tx); }
  .phone b { font-size: 28px; letter-spacing: 0.08em; color: var(--gold); font-variant-numeric: tabular-nums; }
</style>
