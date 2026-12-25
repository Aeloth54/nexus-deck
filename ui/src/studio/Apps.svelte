<script lang="ts">
  import { tr } from '../tr'
  // The apps of the PC, and the page of the deck each one opens: it's written in the pages, as `autoOpen`.
  import { pc, toast } from '../link.svelte'
  import { openMenu } from './context.svelte'
  import type { Program } from './ProgramPicker.svelte'
  import { api, attempt, commit, pageNames, studio } from './store.svelte'

  interface App { exe: string; name: string; path: string; page: string }
  let found = $state<Program[] | null>(null)
  attempt(api<Program[]>('programs')).then((p) => (found = p ?? []))
  const programs = $derived((found ?? []).filter((p) => !p.game && p.exe))
  /** Chosen by its file: it's saved once it has a page. */
  let fresh = $state<Program | null>(null)
  let picked = $state('')
  let query = $state('')
  const lost = $state<Record<string, boolean>>({})

  const auto = (page: string) => studio.config?.pages[page]?.autoOpen as { apps?: string[]; when?: string } | undefined
  const all = $derived.by(() => {
    const list = new Map<string, App>()
    // More names for one program: the shortest is its own, the others are ways to start it.
    for (const p of [...programs].sort((a, b) => a.name.length - b.name.length)) if (!list.has(p.exe)) list.set(p.exe, { ...p, page: '' })
    if (fresh) list.set(fresh.exe, { ...fresh, page: '' })
    for (const page of pageNames()) for (const one of auto(page)?.apps ?? []) {
      const exe = one.toLowerCase()
      const now = list.get(exe)
      if (!now?.page) list.set(exe, { exe, name: now?.name ?? exe.replace(/\.exe$/, ''), path: now?.path ?? '', page })
    }
    // First those with a page, then the open ones.
    const rank = (a: App) => (a.page ? 0 : a.exe === fresh?.exe ? 1 : pc.running.includes(a.exe) ? 2 : 3)
    return [...list.values()].sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name))
  })
  const shown = $derived(all.filter((a) => `${a.name} ${a.exe}`.toLowerCase().includes(query.trim().toLowerCase())))
  const app = $derived(shown.find((a) => a.exe === picked) ?? shown[0])
  const front = $derived(!!app?.page && auto(app.page)?.when === 'focus')
  const others = $derived(app?.page ? all.filter((a) => a.page === app.page && a.exe !== app.exe).map((a) => a.name) : [])

  /** An app opens one page only; none takes it off the list. */
  function assign(exe: string, page: string) {
    for (const name of pageNames()) {
      const now = auto(name)
      if (now?.apps?.some((a) => a.toLowerCase() === exe)) studio.config!.pages[name].autoOpen = { ...now, apps: now.apps.filter((a) => a.toLowerCase() !== exe) }
    }
    if (page) studio.config!.pages[page].autoOpen = { when: 'open', ...auto(page), apps: [...(auto(page)?.apps ?? []), exe] }
    if (fresh?.exe === exe) fresh = null
    commit()
  }
  async function file() {
    const path = (await attempt(api<{ path: string | null }>('choose/program', 'POST')))?.path
    if (!path) return
    const exe = path.split('\\').at(-1)!.toLowerCase()
    if (!exe.endsWith('.exe')) return toast(tr('The app’s program is needed, an .exe file'))
    if (!all.some((a) => a.exe === exe)) fresh = { name: path.split('\\').at(-1)!.slice(0, -4), exe, path, game: false }
    picked = exe
    query = ''
  }
  function context(e: MouseEvent, a: App) {
    picked = a.exe
    openMenu(e, [
      ...pageNames().map((name) => ({ icon: name === a.page ? 'fa-solid fa-circle-check' : 'fa-regular fa-circle', name, run: () => assign(a.exe, name) })),
      null,
      { icon: a.page ? 'fa-regular fa-circle' : 'fa-solid fa-circle-check', name: tr('No page'), run: () => assign(a.exe, '') },
    ])
  }
</script>

{#snippet picture(a: App)}
  {#if a.path && !lost[a.path]}<img src="/api/programs/icon?path={encodeURIComponent(a.path)}" alt="" loading="lazy" draggable="false" onerror={() => (lost[a.path] = true)} />
  {:else}<i class="fa-solid fa-window-maximize"></i>{/if}
{/snippet}

<div class="page">
  <div class="left">
    <p>{tr('Choose a page for an app: when you open the app, the phone goes to that page by itself.')}</p>
    <div class="row">
      <input class="grow" type="search" placeholder={tr('Search an app')} aria-label={tr('Search an app')} bind:value={query} />
      <button onclick={file}>{tr('Add from the PC…')}</button>
    </div>
    <div class="apps">
      {#each shown as a (a.exe)}
        <button class="app" aria-pressed={a.exe === app?.exe} title={a.exe} onclick={() => (picked = a.exe)} oncontextmenu={(e) => context(e, a)}>
          {@render picture(a)}
          <span><b>{a.name}</b><small class={{ own: a.page }}>{a.page || tr('No page')}</small></span>
          {#if pc.running.includes(a.exe)}<em title={tr('Running')}></em>{/if}
        </button>
      {/each}
    </div>
    {#if !shown.length}<p role="status">{found ? tr('Nothing with this name.') : tr('Looking for programs…')}</p>{/if}
  </div>
  {#if app}
    <aside class="fields">
      <div class="head">{@render picture(app)}<div><h2>{app.name}</h2><small>{app.exe}</small></div></div>
      <label for="apage">{tr('On the phone it opens')}</label>
      <select id="apage" value={app.page} onchange={(e) => assign(app.exe, e.currentTarget.value)}>
        <option value="">{tr('No page')}</option>
        {#each pageNames() as name (name)}<option value={name}>{name}</option>{/each}
      </select>
      {#if app.page}
        <label for="awhen">{tr('When it opens')}</label>
        <select id="awhen" value={front ? 'focus' : 'open'} onchange={(e) => { studio.config!.pages[app.page].autoOpen = { ...auto(app.page), when: e.currentTarget.value }; commit() }}>
          <option value="open">{tr('While the app is open')}</option><option value="focus">{tr('Only while it’s in the foreground')}</option>
        </select>
        {#if others.length}<p>{tr('This also counts for {0}, which opens the same page.', others.join(', '))}</p>{/if}
      {/if}
    </aside>
  {/if}
</div>

<style>
  .page { width: 100%; max-width: 1180px; display: grid; grid-template-columns: minmax(0, 1fr) 270px; gap: 18px; align-items: start; }
  .left { display: grid; gap: 14px; }
  p { margin: 0; }
  .apps { display: grid; grid-template-columns: repeat(auto-fill, minmax(210px, 1fr)); gap: 10px; }
  .apps .app { height: auto; min-width: 0; padding: 12px; display: flex; align-items: center; gap: 12px; text-align: left; background: var(--s1); }
  .apps .app:hover { background: var(--s2); }
  .apps [aria-pressed='true'] { outline: 2px solid var(--gold); }
  .app span { flex: 1; min-width: 0; }
  img, .app > i, .head > i { flex: none; width: 32px; height: 32px; object-fit: contain; }
  .app > i, .head > i { display: grid; place-items: center; font-size: 20px; color: var(--blue); }
  b, .app small { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  b { font-weight: 600; }
  small { font-size: 12px; color: var(--dim); }
  .own { color: var(--gold); }
  em { flex: none; width: 8px; height: 8px; border-radius: 50%; background: var(--blue); }
  aside { position: sticky; top: 0; background: var(--s1); border-radius: var(--r); padding: 16px; }
  aside p { font-size: 12.5px; }
  .head { display: flex; gap: 12px; align-items: center; margin-bottom: 4px; }
  .head div { min-width: 0; overflow-wrap: anywhere; }
  .head h2 { font-size: 16px; }
</style>
