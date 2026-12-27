<!-- Scenes: the PC as it was when they were saved, ready to come back with one click. -->
<script lang="ts">
  import { tr } from '../tr'
  import Icon from '../Icon.svelte'
  import { icons, wantIcon } from '../bar/host.svelte'
  import { pc, toast } from '../link.svelte'
  import HomePicker from './HomePicker.svelte'
  import { house, refresh } from './home.svelte'
  import IconPicker from './IconPicker.svelte'
  import { around, desk, read, title, type Monitor } from './monitors.svelte'
  import { isBrowser, kept, type Scene, type Spot } from './scenes'
  import { api, attempt, note, pageNames, type Step } from './store.svelte'

  read()
  let scenes = $state<Scene[] | null>(null)
  let chosen = $state('')
  let picked = $state<number | null>(null)
  let painting = $state(false)
  let homes = $state(false)
  let busy = $state(false)
  api<{ scenes: Scene[] }>('scenes').then((now) => (scenes = now.scenes), () => {})

  const scene = $derived(scenes?.find((s) => s.id === chosen) ?? scenes?.[0])
  const spot = $derived(picked === null ? undefined : scene?.windows[picked])
  const monitors = $derived(desk.now?.monitors ?? [])
  const box = $derived(around(monitors.map((m) => m.place)))
  const groups = $derived(desk.now?.settings.sets ?? [])
  $effect(() => scene?.windows.forEach((w) => wantIcon(w.path)))
  $effect(() => void (scene?.home && refresh()))

  let last: Promise<unknown> = Promise.resolve()
  /** One at a time, or an older one could arrive last. */
  function save() {
    const all = $state.snapshot(scenes!)
    last = last.then(() => attempt(api('scenes', 'PUT', all)))
    return last
  }
  const back = (all: Scene[]): Step => async () => {
    const now = $state.snapshot(scenes!)
    scenes = all
    picked = null
    await save()
    return back(now)
  }
  async function look() {
    busy = true
    // What was written a moment ago is still on its way.
    await last
    const now = await attempt(api<Scene>('scenes/now'))
    busy = false
    return now
  }
  async function add() {
    const now = await look()
    if (!now) return
    const names = scenes!.map((s) => s.name)
    let name = tr('New scene')
    for (let n = 2; names.includes(name); n++) name = tr('New scene {0}', n)
    scenes!.push({ ...now, id: crypto.randomUUID(), name, icon: 'fa-solid fa-clapperboard' })
    chosen = scenes!.at(-1)!.id
    picked = null
    save()
  }
  /** What is switched off stays off, and each app keeps the sites chosen for it. */
  async function renew() {
    const now = await look()
    if (!now || !scene) return
    note(back($state.snapshot(scenes!)))
    Object.assign(scene, kept($state.snapshot(scene) as Scene, now))
    picked = null
    save()
    toast(tr('The scene is now like the PC'))
  }
  async function toggle(key: 'audio' | 'lights' | 'walls' | 'page' | 'home', on: boolean) {
    const it = scene!
    if (key === 'home') {
      if (on) homes = true
      else it.home = null
    } else if (key === 'page') it.page = on ? (pageNames()[0] ?? null) : null
    else if (!on) it[key] = null
    else {
      const now = await look()
      if (!now) return
      if (key === 'walls') it.walls = now.walls ?? groups[0]?.id ?? null
      else (it[key] as unknown) = now[key]
      if (!it[key]) toast(key === 'walls' ? tr('Create a group of wallpapers in Screens first.') : tr('No monitor answers about its brightness.'))
    }
    save()
  }
  function drop() {
    const all = $state.snapshot(scenes!)
    note(back(all))
    scenes = all.filter((s) => s.id !== scene!.id)
    picked = null
    save()
    toast(tr('Scene removed: Ctrl+Z brings it back'))
  }
  const start = async (id: string) => {
    await last
    attempt(api('scenes/start', 'POST', { id }))
  }

  function summary(s: Scene) {
    const n = s.windows.length
    const bright = Object.values(s.lights ?? {})
    const parts = [
      n && (n === 1 ? tr('1 window') : tr('{0} windows', n)),
      s.audio?.output?.[1].replace(/ \(.*\)$/, ''),
      bright.length && `${Math.max(...bright)}%`,
    ]
    return parts.filter(Boolean).join(', ') || tr('Nothing yet')
  }

  // --- The map
  const onScreen = (m: Monitor) => scene!.windows.map((w, at) => ({ w, at })).filter(({ w }) => w.screen === m.id || (m.primary && !monitors.some((o) => o.id === w.screen)))
  const area = (w: Spot) => (w.state === 'full' ? [0, 0, 1, 1] : w.part)
  /** Those that can't be seen on the map: small, or behind another one. */
  const hidden = $derived.by(() => {
    if (!scene) return new Set<number>()
    const out = new Set<number>()
    for (const m of monitors) {
      const all = onScreen(m)
      for (const [n, { w, at }] of all.entries()) {
        const [x, y, wide, high] = area(w)
        const over = all.slice(0, n).some(({ w: o }) => {
          const [ox, oy, ow, oh] = area(o)
          return o.state !== 'away' && ox <= x + 0.03 && oy <= y + 0.03 && ox + ow >= x + wide - 0.03 && oy + oh >= y + high - 0.03
        })
        if (over || w.state === 'away') out.add(at)
      }
    }
    return out
  })
  const near = (n: number) => Math.min(1, Math.max(0, n))
  function place(w: Spot) {
    const [x, y, wide, high] = area(w)
    const [l, t] = [near(x), near(y)]
    return `left:${l * 100}%;top:${t * 100}%;width:${(near(x + wide) - l) * 100}%;height:${(near(y + high) - t) * 100}%`
  }
  const tints = ['#7c8cf8', '#5cc8f0', '#e6bd6a', '#5fce86', '#c38df0', '#f08a7c', '#7fd6c2', '#f0a35c']
  const tint = (w: Spot) => tints[[...(w.exe || w.path)].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7) % tints.length]

  // --- The chosen window
  let sites = $state(false)
  function choose(at: number) {
    picked = picked === at ? null : at
    sites = !!scene!.windows[at].open.length
  }
  function site(at: number, text: string) {
    if (text.trim()) spot!.open[at] = text.trim()
    else spot!.open.splice(at, 1)
    save()
  }
  async function folder() {
    const it = spot!
    const path = (await attempt(api<{ path: string | null }>('choose/folder', 'POST')))?.path
    if (path) {
      it.open = [path]
      save()
    }
  }
  const nameOf = (id: string) => (id === 'master' ? tr('Volume') : (pc.faders?.choices.find((c) => c.id === id)?.name ?? id.replace(/^app:/, '').replace(/\.exe$/, '')))
  const sound = $derived.by(() => {
    if (!scene?.audio) return tr('It stays as it is')
    const { output, levels } = scene.audio
    const all = Object.entries(levels).filter(([id]) => !id.startsWith('app:')).sort(([a], [b]) => +(b === 'master') - +(a === 'master'))
    const said = all.map(([id, v]) => `${nameOf(id)} ${v}%`).join(', ')
    return [output && tr('Plays on: {0}.', output[1]), said].filter(Boolean).join(' ')
  })
  const lights = $derived.by(() => {
    const all = Object.entries(scene?.lights ?? {})
    if (!scene?.lights) return tr('The brightness stays as it is')
    if (new Set(all.map(([, v]) => v)).size === 1) return tr('Brightness {0}%', all[0][1])
    return all.map(([id, v]) => { const m = monitors.find((o) => o.id === id); return `${m ? title(m) : tr('Disconnected screen')} ${v}%` }).join(', ')
  })
</script>

{#snippet picture(w: Spot)}
  {#if icons[w.path]}<img src={icons[w.path]} alt="" draggable="false" />{:else}<i class="fa-solid fa-window-maximize"></i>{/if}
{/snippet}

<section class="scenes">
  <header>
    <h1>{tr('Scenes')}</h1>
    <button class="main" disabled={busy || !scenes} onclick={add}><i class="fa-solid fa-camera"></i> {tr('New: save how it is now')}</button>
  </header>
  {#if scenes && !scenes.length}
    <p>{tr('Put windows, volume and brightness the way you like them for something, such as work or a movie, then save. One click brings everything back: open apps go to their place, the others are opened.')}</p>
  {:else if scenes && scene}
    <div class="cards">
      {#each scenes as s (s.id)}
        <button class={['card', { now: s === scene }]} aria-pressed={s === scene} onclick={() => { chosen = s.id; picked = null }}>
          <span class="face"><Icon icon={s.icon || 'fa-solid fa-clapperboard'} /></span>
          <span><b>{s.name || tr('Without a name')}</b><small>{summary(s)}</small></span>
        </button>
      {/each}
    </div>

    <article class="map">
      <div class="row">
        <button class="face" onclick={() => (painting = true)} aria-label={tr('Change the icon')} title={tr('Change the icon')}><Icon icon={scene.icon || 'fa-solid fa-clapperboard'} /></button>
        <input bind:value={scene.name} onchange={save} maxlength="60" aria-label={tr('Name of the scene')} placeholder={tr('Name of the scene')} spellcheck="false" />
        <span class="grow"></span>
        <button class="quiet" onclick={drop} aria-label={tr('Remove the scene')} title={tr('Remove the scene')}><i class="fa-solid fa-trash"></i></button>
        <button disabled={busy} onclick={renew}><i class="fa-solid fa-camera"></i> {tr('Update to how it is now')}</button>
        <button class="main" onclick={() => start(scene.id)}><i class="fa-solid fa-play"></i> {tr('Start#scene')}</button>
      </div>
      {#if monitors.length}
        <div class="desk" style:aspect-ratio="{box.w} / {box.h}" style:width="min(100%, 900px, {Math.round((250 * box.w) / box.h)}px)">
          {#each monitors as m (m.id)}
            <div class="screen" style="left:{((m.place.x - box.x) / box.w) * 100}%;top:{((m.place.y - box.y) / box.h) * 100}%;width:{(m.place.w / box.w) * 100}%;height:{(m.place.h / box.h) * 100}%">
              <div>
                {#each onScreen(m).filter(({ at }) => !hidden.has(at)).reverse() as { w, at } (at)}
                  <button class={['window', { now: picked === at }]} style="{place(w)};--tint:{tint(w)}" aria-pressed={picked === at} title={w.title || w.name} onclick={() => choose(at)}>
                    {@render picture(w)}<span>{w.name}</span>
                  </button>
                {/each}
              </div>
              <small>{title(m)}</small>
            </div>
          {/each}
        </div>
      {/if}
      {#if hidden.size}
        <div class="others">
          <small>{tr('Behind the others or minimized')}</small>
          {#each scene.windows as w, at (at)}
            {#if hidden.has(at)}<button class={{ now: picked === at }} aria-pressed={picked === at} title={w.title} onclick={() => choose(at)}>{@render picture(w)}<span>{w.name}</span></button>{/if}
          {/each}
        </div>
      {/if}
      <p>{scene.windows.length ? tr('Click a window to choose what it opens, or to take it out of the scene.') : tr('This scene moves no windows.')}</p>
    </article>

    <div class="under">
      <article class="rows">
        {#snippet row(icon: string, name: string, text: string, on: boolean, change: (on: boolean) => void)}
          <label><i class="fa-solid {icon}"></i><span><b>{name}</b><small>{text}</small></span><input type="checkbox" class="sw" checked={on} disabled={busy} onchange={(e) => { const it = e.currentTarget; change(it.checked); queueMicrotask(() => (it.checked = on)) }} /></label>
        {/snippet}
        {@render row('fa-volume-high', 'Audio', sound, !!scene.audio, (on) => toggle('audio', on))}
        {@render row('fa-sun', tr('Screens'), lights, !!scene.lights, (on) => toggle('lights', on))}
        {@render row('fa-image', tr('Wallpapers'), scene.walls ? tr('Group {0}', groups.find((g) => g.id === scene.walls)?.name ?? tr('that no longer exists')) : tr('They stay as they are'), !!scene.walls, (on) => toggle('walls', on))}
        {#if scene.walls && groups.length > 1}
          <div class="part"><select bind:value={scene.walls} onchange={save} aria-label={tr('Wallpapers')}>{#each groups as g (g.id)}<option value={g.id}>{g.name}</option>{/each}</select></div>
        {/if}
        {@render row('fa-mobile-screen', tr('Page of the deck'), scene.page ?? tr('It stays on its page'), !!scene.page, (on) => toggle('page', on))}
        {#if scene.page}
          <div class="part"><select bind:value={scene.page} onchange={save} aria-label={tr('Page of the deck')}>{#each new Set([...pageNames(), scene.page]) as p (p)}<option value={p}>{p}</option>{/each}</select></div>
        {/if}
        {@render row('fa-house', tr('Home'), scene.home ? (house.list.find((e) => e.id === scene.home)?.name ?? scene.home) : tr('A scene or a script of Home Assistant'), !!scene.home, (on) => toggle('home', on))}
        {@render row('fa-window-minimize', tr('Hide the other windows'), tr('Those that aren’t in the scene are minimized, not closed'), scene.alone, (on) => { scene.alone = on; save() })}
      </article>

      {#if spot}
        <article class="fields">
          <h2>{@render picture(spot)} {spot.name}</h2>
          {#if spot.title}<small>{spot.title}</small>{/if}
          {#if isBrowser(spot.exe)}
            <span>{tr('What it opens')}</span>
            <div class="tabs">
              <button aria-pressed={sites} onclick={() => (sites = true)}>{tr('These sites')}</button>
              <button aria-pressed={!sites} onclick={() => { sites = false; spot.open = []; save() }}>{tr('As the browser wants')}</button>
            </div>
            {#if sites}
              {#each spot.open as address, at (at)}
                <input value={address} onchange={(e) => site(at, e.currentTarget.value)} aria-label={tr('Site')} spellcheck="false" />
              {/each}
              {#key spot.open.length}<input placeholder={tr('Add a site')} onchange={(e) => site(spot.open.length, e.currentTarget.value)} aria-label={tr('Add a site')} spellcheck="false" />{/key}
            {/if}
          {:else if spot.exe === 'explorer.exe'}
            <span>{tr('What it opens')}</span>
            <button onclick={folder}>{spot.open[0] ?? tr('Choose a folder…')}</button>
          {/if}
          <span>{tr('If it’s already open')}</span>
          <div class="tabs">
            <button aria-pressed={!spot.fresh} onclick={() => { spot.fresh = false; save() }}>{tr('Moves it')}</button>
            <button aria-pressed={spot.fresh} onclick={() => { spot.fresh = true; save() }}>{tr('Opens another one')}</button>
          </div>
          {#if sites && spot.open.length && !spot.fresh}<small>{tr('The sites are opened only when the browser is closed.')}</small>{/if}
          <button class="quiet bad" onclick={() => { const at = picked!; picked = null; scene.windows.splice(at, 1); save() }}>{tr('Take it out of the scene')}</button>
        </article>
      {/if}
    </div>
  {/if}
</section>

{#if painting && scene}<IconPicker value={scene.icon} onpick={(icon) => { scene.icon = icon; save() }} onclose={() => (painting = false)} />{/if}
{#if homes && scene}<HomePicker only={/^(scene|script)\./} onpick={(e) => { scene.home = e.id; save() }} onclose={() => (homes = false)} />{/if}

<style>
  header { width: 100%; display: flex; align-items: center; justify-content: space-between; gap: 16px; }
  header, .cards, .under, section.scenes > article { width: 100%; max-width: 1000px; }
  article { background: var(--s1); border-radius: var(--r); }
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 10px; }
  button.card { height: auto; min-height: 66px; padding: 12px 18px; display: flex; align-items: center; gap: 16px; text-align: left; background: var(--s1); border-radius: var(--r); }
  .card.now { box-shadow: 0 0 0 2px var(--gold); }
  .card span:last-child { min-width: 0; display: grid; gap: 3px; }
  .card :is(b, small) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .card small { color: var(--dim); font-size: 13px; }
  .face { color: var(--gold); font-size: 20px; display: grid; place-items: center; min-width: 26px; }
  .map { padding: 16px; display: grid; gap: 14px; justify-items: center; }
  .map > .row { width: 100%; flex-wrap: wrap; }
  .map .row input { width: 220px; }
  .map button.face { width: 40px; padding: 0; font-size: 17px; }
  .map p { font-size: 13px; }
  .desk { position: relative; margin-bottom: 20px; }
  .screen { position: absolute; padding: 0 3px; }
  .screen > div { position: relative; width: 100%; height: 100%; overflow: hidden; border-radius: 7px; background: var(--s2); border: 4px solid var(--s3); }
  .screen > small { display: block; margin-top: 4px; text-align: center; font-size: 12px; color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  button.window { position: absolute; height: auto; padding: 4px; display: grid; place-content: center; justify-items: center; gap: 5px; overflow: hidden; border-radius: 5px; font-size: 12px; background: color-mix(in srgb, var(--tint) 28%, var(--s1)); border: 1px solid var(--s2); border-top: 3px solid var(--tint); }
  button.window:hover { background: color-mix(in srgb, var(--tint) 42%, var(--s1)); }
  .window.now { outline: 2px solid var(--gold); outline-offset: -2px; }
  .window span { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  img { width: 22px; height: 22px; object-fit: contain; }
  .window i { font-size: 18px; color: var(--tint); }
  .others { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 6px; }
  .others small { color: var(--dim); }
  .others button { display: flex; align-items: center; gap: 7px; height: 30px; padding: 0 10px; font-size: 13px; }
  .others img { width: 16px; height: 16px; }
  .others .now { box-shadow: 0 0 0 2px var(--gold); }
  .under { display: flex; align-items: flex-start; gap: 12px; }
  .rows { flex: 1; min-width: 0; }
  .rows label > i { width: 20px; text-align: center; color: var(--blue); }
  .rows label { gap: 16px !important; }
  .rows .part { padding: 0 18px 13px 54px !important; border: 0 !important; }
  .rows .part select { width: 100%; }
  article.fields { width: 320px; flex: none; padding: 16px; }
  .fields h2 { display: flex; align-items: center; gap: 10px; font-size: 16px; }
  .fields > small { color: var(--dim); overflow-wrap: anywhere; line-height: 1.4; }
  .fields > span { margin-top: 6px; color: var(--dim); font-size: 12px; }
  .tabs { display: grid; grid-template-columns: 1fr 1fr; gap: 3px; padding: 3px; border-radius: 8px; background: var(--s2); }
  .tabs button { height: 30px; padding: 0 6px; background: none; font-size: 13px; }
  .tabs [aria-pressed='true'] { background: var(--s3); font-weight: 600; }
  @media (max-width: 1000px) { .under { flex-direction: column; } .rows, article.fields { width: 100%; } }
</style>
