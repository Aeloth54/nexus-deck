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
  <div class="fields">
    <h2>{tr('Page')}</h2>
    <label for="pname">{tr('Name')}</label>
    <input id="pname" value={studio.page} onchange={(e) => { rename(studio.page, e.currentTarget.value); e.currentTarget.value = studio.page }} />
    <div class="two">
      <div><label for="rows">{tr('Rows')}</label><input id="rows" type="number" min="1" max="20" value={page.rows} onchange={(e) => { size('rows', +e.currentTarget.value); e.currentTarget.value = `${page.rows}` }} /></div>
      <div><label for="cols">{tr('Columns')}</label><input id="cols" type="number" min="1" max="20" value={page.cols} onchange={(e) => { size('cols', +e.currentTarget.value); e.currentTarget.value = `${page.cols}` }} /></div>
    </div>
    <label class="check"><input type="checkbox" checked={studio.config!.active_page === studio.page} onchange={() => { studio.config!.active_page = studio.page; commit() }} /> {tr('Opens first')}</label>
    <label class="check"><input type="checkbox" checked={page.isHidden ?? false} onchange={(e) => set('isHidden', e.currentTarget.checked)} /> {tr('Hidden: only a game, an app or a button opens it')}</label>

    <details open={auto.apps?.length > 0}>
      <summary>{tr('Opens by itself with an app')}</summary>
      {#each auto.apps ?? [] as exe, i (i)}
        <div class="row"><span class="grow">{exe}</span><button class="quiet" onclick={() => set('autoOpen', { ...auto, apps: auto.apps.filter((a: string) => a !== exe) })}>{tr('Remove')}</button></div>
      {/each}
      <button class="full" onclick={() => (apps = true)}>{tr('Add an app…')}</button>
      <label class="check"><input type="checkbox" checked={auto.when === 'focus'} onchange={(e) => set('autoOpen', { ...auto, when: e.currentTarget.checked ? 'focus' : 'open' })} /> {tr('Only while it’s in the foreground')}</label>
    </details>

    <details open={!!page.background}>
      <summary>{tr('Background')}</summary>
      <div class="row">
        <button class="grow" onclick={image}>{tr('Choose a picture…')}</button>
        <input type="color" aria-label={tr('Background color')} value={page.background?.color ?? '#0a0c10'} onchange={(e) => back('color', e.currentTarget.value)} />
      </div>
      {#if page.background?.image}
        <label for="dim">{tr('How much to darken the picture')}</label>
        <input id="dim" type="range" min="0" max="80" step="5" value={page.background.dim ?? 40} onchange={(e) => back('dim', +e.currentTarget.value)} />
      {/if}
      {#if page.background}<button class="quiet" onclick={() => set('background', undefined)}>{tr('Remove the background')}</button>{/if}
    </details>

    <details>
      <summary>{tr('Top bar')}</summary>
      <label class="check"><input type="checkbox" checked={own} onchange={(e) => set('top_bar', e.currentTarget.checked ? { ...$state.snapshot(bar), mode: 'custom', show: true } : undefined)} /> {tr('Different only on this page')}</label>
      {#each kinds as [kind, name] (kind)}
        <label class="check"><input type="checkbox" checked={!!has(kind)} onchange={(e) => { const on = e.currentTarget.checked; editBar((items) => [...items.filter((i) => i.type !== kind), ...(on ? [{ type: kind, label: true }] : [])]) }} /> {name}</label>
      {/each}
      {#if has('clock')}
        <label class="check"><input type="checkbox" checked={has('clock').secs ?? false} onchange={(e) => { const on = e.currentTarget.checked; editBar((items) => items.map((i) => (i.type === 'clock' ? { ...i, secs: on } : i))) }} /> {tr('Seconds in the clock')}</label>
      {/if}
      {#if has('weather')}
        <label for="city">{tr('City for the weather')}</label>
        <input id="city" value={has('weather').city ?? ''} onchange={(e) => { const city = e.currentTarget.value.trim(); editBar((items) => items.map((i) => (i.type === 'weather' ? { ...i, city } : i))) }} />
      {/if}
    </details>

    <div class="two"><button onclick={() => copyPage(studio.page)}>{tr('Duplicate')}</button><button class="bad" onclick={() => dropPage(studio.page)}>{tr('Delete')}</button></div>
  </div>
  {#if apps}<ProgramPicker onclose={() => (apps = false)} onpick={(p) => p.exe && set('autoOpen', { ...auto, apps: [...new Set([...(auto.apps ?? []), p.exe])] })} />{/if}
{:else}
  <p>{tr('Choose an item in the folder to edit it.')}</p>
{/if}

<style>.bad { color: var(--bad); }</style>
