<script lang="ts">
  import { tr } from '../tr'
  // The apps that open a page of the deck by themselves. They are written in the pages, as `autoOpen`.
  import { pc, toast } from '../link.svelte'
  import { openMenu } from './context.svelte'
  import ProgramPicker, { type Program } from './ProgramPicker.svelte'
  import { api, commit, pageNames, studio } from './store.svelte'

  interface App { exe: string; name: string; path: string; page: string }
  let programs = $state<Program[]>([])
  api<Program[]>('programs').then((p) => (programs = p), () => {})
  /** Just added: it's saved once it has a page. */
  let fresh = $state<Program | null>(null)
  let picked = $state('')
  let adding = $state(false)
  const lost = $state<Record<string, boolean>>({})

  const auto = (page: string) => studio.config?.pages[page]?.autoOpen as { apps?: string[]; when?: string } | undefined
  const all = $derived.by(() => {
    const found = new Map<string, App>()
    const add = (exe: string, page: string) => {
      const p = programs.find((p) => p.exe === exe)
      if (!found.has(exe)) found.set(exe, { exe, name: p?.name ?? exe.replace(/\.exe$/, ''), path: p?.path ?? '', page })
    }
    for (const page of pageNames()) for (const exe of auto(page)?.apps ?? []) add(exe.toLowerCase(), page)
    if (fresh && !found.has(fresh.exe)) found.set(fresh.exe, { ...fresh, page: '' })
    return [...found.values()].sort((a, b) => a.name.localeCompare(b.name))
  })
  const app = $derived(all.find((a) => a.exe === picked) ?? all[0])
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
  function add(p: Program) {
    if (!p.exe) return toast(tr('The app’s program is needed, an .exe file'))
    const exe = p.exe.toLowerCase()
    picked = exe
    if (!all.some((a) => a.exe === exe)) fresh = { ...p, exe }
  }
  function context(e: MouseEvent, a: App) {
    picked = a.exe
    openMenu(e, [
      ...pageNames().map((name) => ({ icon: name === a.page ? 'fa-solid fa-circle-check' : 'fa-regular fa-circle', name, run: () => assign(a.exe, name) })),
      null,
      { icon: 'fa-solid fa-trash', name: tr('Remove from the apps'), bad: true, run: () => assign(a.exe, '') },
    ])
  }
</script>

{#snippet picture(a: App)}
  {#if a.path && !lost[a.path]}<img src="/api/programs/icon?path={encodeURIComponent(a.path)}" alt="" draggable="false" onerror={() => (lost[a.path] = true)} />
  {:else}<i class="fa-solid fa-window-maximize"></i>{/if}
{/snippet}

<div class="page">
  <div class="left">
    <div class="row">
      <p class="grow">{tr('When you open one of these apps, the phone goes to its page by itself.')}</p>
      <button onclick={() => (adding = true)}><i class="fa-solid fa-plus"></i> {tr('Add an app')}</button>
    </div>
    <div class="apps">
      {#each all as a (a.exe)}
        <button class="app" aria-pressed={a.exe === app?.exe} title={a.exe} onclick={() => (picked = a.exe)} oncontextmenu={(e) => context(e, a)}>
          {@render picture(a)}
          <span><b>{a.name}</b><small class={{ own: a.page }}>{a.page || tr('Page to choose')}</small></span>
          {#if pc.running.includes(a.exe)}<em title={tr('Running')}></em>{/if}
        </button>
      {/each}
    </div>
    {#if !all.length}<p role="status">{tr('No apps yet. Add the first one, for example the program you edit videos with.')}</p>{/if}
  </div>
  {#if app}
    <aside class="fields">
      <div class="head">{@render picture(app)}<div><h2>{app.name}</h2><small>{app.exe}</small></div></div>
      <label for="apage">{tr('On the phone it opens')}</label>
      <select id="apage" value={app.page} onchange={(e) => assign(app.exe, e.currentTarget.value)}>
        {#if !app.page}<option value="" disabled>{tr('Choose a page')}</option>{/if}
        {#each pageNames() as name (name)}<option value={name}>{name}</option>{/each}
      </select>
      {#if app.page}
        <label for="awhen">{tr('When it opens')}</label>
        <select id="awhen" value={front ? 'focus' : 'open'} onchange={(e) => { studio.config!.pages[app.page].autoOpen = { ...auto(app.page), when: e.currentTarget.value }; commit() }}>
          <option value="open">{tr('While the app is open')}</option><option value="focus">{tr('Only while it’s in the foreground')}</option>
        </select>
        {#if others.length}<p>{tr('This also counts for {0}, which opens the same page.', others.join(', '))}</p>{/if}
      {/if}
      <button class="bad" onclick={() => assign(app.exe, '')}>{tr('Remove from the apps')}</button>
    </aside>
  {/if}
</div>

{#if adding}<ProgramPicker onclose={() => (adding = false)} onpick={add} />{/if}

<style>
  .page { width: 100%; max-width: 1180px; display: grid; grid-template-columns: minmax(0, 1fr) 270px; gap: 18px; align-items: start; }
  .left { display: grid; gap: 14px; }
  .row i { margin-right: 4px; font-size: 12px; }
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
  .bad { margin-top: 8px; color: var(--bad); }
</style>
