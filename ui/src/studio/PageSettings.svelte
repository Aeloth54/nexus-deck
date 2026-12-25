<script lang="ts">
  import { tr } from '../tr'
  import { toast } from '../link.svelte'
  import ProgramPicker from './ProgramPicker.svelte'
  import { api, attempt, commit, copyPage, dropPage, rename, studio } from './store.svelte'

  const page = $derived(studio.config?.pages[studio.page])
  let apps = $state(false)

  function set(key: string, value: unknown) {
    page![key] = value
    commit()
  }
  /** A smaller grid must not hide items. */
  function size(key: 'rows' | 'cols', value: number) {
    const [at, span] = key === 'rows' ? (['y', 'h'] as const) : (['x', 'w'] as const)
    const need = Math.max(1, ...page!.buttons.filter((b) => b).map((b) => b![at] + (b![span] || 1)))
    if (value < need) toast(tr('There are items up to {0}: move them first', need))
    set(key, Math.min(20, Math.max(need, Math.round(value) || 1)))
  }
  function back(key: string, value: unknown) {
    set('background', { ...page!.background, [key]: value })
  }
  async function image() {
    const path = (await attempt(api<{ path: string | null }>('choose/background', 'POST')))?.path
    if (path) back('image', path)
  }

  // The top bar: common to all the pages, or only this page's.
  const kinds: [string, string][] = [['cpu', 'CPU'], ['gpu', 'GPU'], ['ram', 'RAM'], ['cpu_temp', tr('CPU temperature')], ['gpu_temp', tr('GPU temperature')], ['media', tr('Track')], ['mic', tr('Microphone')], ['volume', 'Volume'], ['weather', tr('Weather')], ['date', tr('Date')], ['clock', tr('Time')]]
  const own = $derived(page?.top_bar?.mode === 'custom')
  const bar = $derived(own ? page!.top_bar : (studio.config!.top_bar ?? { items: [] }))
  const has = (kind: string) => (bar.items ?? []).find((i: any) => i.type === kind)
  function editBar(change: (items: any[]) => any[]) {
    const items = change($state.snapshot(bar.items ?? []) as any[])
    items.sort((a, b) => kinds.findIndex(([k]) => k === a.type) - kinds.findIndex(([k]) => k === b.type))
    if (own) page!.top_bar.items = items
    else studio.config!.top_bar = { show: true, ...studio.config!.top_bar, items }
    commit()
  }
  const auto = $derived(page?.autoOpen ?? { apps: [], when: 'open' })
</script>

{#if page && studio.folder === null}
  <div class="page fields">
    <h2>{tr('Page')}</h2>
    <label for="pname">{tr('Name')}</label>
    <input id="pname" value={studio.page} onchange={(e) => { rename(studio.page, e.currentTarget.value); e.currentTarget.value = studio.page }} />
    <div class="two">
      <div><label for="rows">{tr('Rows')}</label><input id="rows" type="number" min="1" max="20" value={page.rows} onchange={(e) => { size('rows', +e.currentTarget.value); e.currentTarget.value = `${page.rows}` }} /></div>
      <div><label for="cols">{tr('Columns')}</label><input id="cols" type="number" min="1" max="20" value={page.cols} onchange={(e) => { size('cols', +e.currentTarget.value); e.currentTarget.value = `${page.cols}` }} /></div>
    </div>
    <div class="switches">
      <label><span><b>{tr('Opens first')}</b><small>{tr('It’s the one the phone starts with')}</small></span><input class="sw" type="checkbox" role="switch" checked={studio.config!.active_page === studio.page} onchange={(e) => { e.currentTarget.checked = true; studio.config!.active_page = studio.page; commit() }} /></label>
      <label><span><b>{tr('Hidden')}</b><small>{tr('Only a game, an app or a button opens it')}</small></span><input class="sw" type="checkbox" role="switch" checked={page.isHidden ?? false} onchange={(e) => set('isHidden', e.currentTarget.checked)} /></label>
    </div>

    {#snippet head(icon: string, name: string, now: string)}
      <summary><i class="fa-solid {icon}"></i><span><b>{name}</b><small>{now}</small></span><i class="fa-solid fa-chevron-down"></i></summary>
    {/snippet}

    <details name="page">
      {@render head('fa-window-restore', tr('Opens by itself with an app'), auto.apps?.length ? auto.apps.join(', ') : tr('With no app'))}
      {#each auto.apps ?? [] as exe, i (i)}
        <div class="row app"><span class="grow">{exe}</span><button class="quiet" onclick={() => set('autoOpen', { ...auto, apps: auto.apps.filter((a: string) => a !== exe) })} aria-label={tr('Remove {0}', exe)}><i class="fa-solid fa-xmark"></i></button></div>
      {/each}
      <button class="full" onclick={() => (apps = true)}><i class="fa-solid fa-plus"></i> {tr('Add an app')}</button>
      {#if auto.apps?.length}
        <label for="auto-when">{tr('When it opens')}</label>
        <select id="auto-when" value={auto.when === 'focus' ? 'focus' : 'open'} onchange={(e) => set('autoOpen', { ...auto, when: e.currentTarget.value })}>
          <option value="open">{tr('While the app is open')}</option><option value="focus">{tr('Only while it’s in the foreground')}</option>
        </select>
      {/if}
    </details>

    <details name="page">
      {@render head('fa-image', tr('Background'), page.background?.image ? tr('A picture') : page.background ? tr('A color') : tr('The usual one'))}
      <div class="row">
        <button class="grow" onclick={image}>{tr('Choose a picture…')}</button>
        <input type="color" aria-label={tr('Background color')} title={tr('Background color')} value={page.background?.color ?? '#0a0c10'} onchange={(e) => back('color', e.currentTarget.value)} />
      </div>
      {#if page.background?.image}
        <label for="dim">{tr('How much to darken the picture')}</label>
        <input id="dim" type="range" min="0" max="80" step="5" value={page.background.dim ?? 40} onchange={(e) => back('dim', +e.currentTarget.value)} />
      {/if}
      {#if page.background}<button class="quiet" onclick={() => set('background', undefined)}>{tr('Remove the background')}</button>{/if}
    </details>

    <details name="page">
      {@render head('fa-window-maximize', tr('Top bar'), own ? tr('Only of this page') : tr('The same on every page'))}
      <div class="switches">
        <label><span><b>{tr('Different only on this page')}</b></span><input class="sw" type="checkbox" role="switch" checked={own} onchange={(e) => set('top_bar', e.currentTarget.checked ? { ...$state.snapshot(bar), mode: 'custom', show: true } : undefined)} /></label>
      </div>
      <div class="chips" role="group" aria-label={tr('Top bar')}>
        {#each kinds as [kind, name] (kind)}
          <button aria-pressed={!!has(kind)} onclick={() => { const on = !has(kind); editBar((items) => [...items.filter((i) => i.type !== kind), ...(on ? [{ type: kind, label: true }] : [])]) }}>{name}</button>
        {/each}
      </div>
      {#if has('clock')}
        <div class="switches"><label><span><b>{tr('Seconds in the clock')}</b></span><input class="sw" type="checkbox" role="switch" checked={has('clock').secs ?? false} onchange={(e) => { const on = e.currentTarget.checked; editBar((items) => items.map((i) => (i.type === 'clock' ? { ...i, secs: on } : i))) }} /></label></div>
      {/if}
      {#if has('weather')}
        <label for="city">{tr('City for the weather')}</label>
        <input id="city" value={has('weather').city ?? ''} onchange={(e) => { const city = e.currentTarget.value.trim(); editBar((items) => items.map((i) => (i.type === 'weather' ? { ...i, city } : i))) }} />
      {/if}
    </details>

    <div class="two end"><button onclick={() => copyPage(studio.page)}><i class="fa-solid fa-clone"></i> {tr('Duplicate')}</button><button class="bad" onclick={() => dropPage(studio.page)}><i class="fa-solid fa-trash"></i> {tr('Delete')}</button></div>
  </div>
  {#if apps}<ProgramPicker onclose={() => (apps = false)} onpick={(p) => p.exe && set('autoOpen', { ...auto, apps: [...new Set([...(auto.apps ?? []), p.exe])] })} />{/if}
{:else}
  <p>{tr('Choose an item in the folder to edit it.')}</p>
{/if}

<style>
  .bad { color: var(--bad); }
  .two i, .full i { margin-right: 4px; font-size: 12px; }
  .end { margin-top: 10px; }
  small { display: block; color: var(--dim); font-size: 12px; line-height: 1.4; }
  b { font-weight: 600; font-size: 13.5px; color: var(--tx); }
  .switches { display: grid; margin: 4px 0; border-radius: 8px; background: var(--s1); }
  .switches label { display: flex; align-items: center; gap: 12px; padding: 10px 12px; color: var(--tx); cursor: pointer; }
  .switches label + label { border-top: 1px solid var(--bg); }
  .switches span { flex: 1; min-width: 0; }
  .page.fields details { padding: 0; border: 0; border-radius: 8px; background: var(--s1); }
  .page.fields details[open] { padding-bottom: 12px; }
  .page.fields details > :not(summary) { margin-inline: 12px; }
  .page.fields details > :is(input, select, button, .row) { width: calc(100% - 24px); }
  .page.fields details .switches { margin: 0; }
  .page.fields details .switches label { padding: 6px 12px; }
  summary { list-style: none; display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 8px; }
  summary:hover { background: var(--s2); }
  summary span { flex: 1; min-width: 0; }
  summary small { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  summary i:first-child { width: 16px; text-align: center; color: var(--blue); }
  summary i:last-child { font-size: 11px; color: var(--dim); transition: transform 0.15s; }
  details[open] summary i:last-child { transform: rotate(180deg); }
  .app span { overflow-wrap: anywhere; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chips button { height: 30px; padding: 0 10px; font-size: 12.5px; color: var(--dim); }
  .chips [aria-pressed='true'] { background: var(--blue-d); color: var(--tx); }
</style>
