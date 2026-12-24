<script lang="ts">
  import { tr } from '../tr'
  // All the games, and at the side what happens with the chosen one.
  import { clock } from '../clock.svelte'
  import { pc, toast } from '../link.svelte'
  import { openMenu } from './context.svelte'
  import { assign, cover, create, describe, forget, iconOf, moments, nameOf, profileOf, profiles, steam, titles, type Title } from './play.svelte'
  import ProgramPicker, { type Program } from './ProgramPicker.svelte'

  let { onprofile }: { onprofile: (id: string) => void } = $props()
  let query = $state('')
  let picked = $state('')
  let adding = $state(false)
  const all = $derived(titles())
  const shown = $derived(all.filter((g) => `${g.title} ${g.exe}`.toLowerCase().includes(query.trim().toLowerCase())))
  const playing = $derived(pc.game && all.find((g) => g.title === pc.game!.title))
  const game = $derived(all.find((g) => g.exe === picked) ?? playing ?? all[0])
  const profile = $derived(game && profileOf(game.exe))
  const time = $derived.by(() => {
    const minutes = Math.max(0, Math.floor((clock.now - pc.gameSince) / 60_000))
    return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`
  })

  function own(g: Title) {
    const id = create(g.title, profileOf(g.exe))
    assign(g, id)
    onprofile(id)
  }
  function add(p: Program) {
    if (!p.exe) return toast(tr('The game’s program is needed, an .exe file'))
    query = ''
    picked = p.exe.toLowerCase()
    if (!all.some((g) => g.exe === picked)) assign({ exe: picked, title: p.name }, 'default')
  }
  function remove(g: Title) {
    forget(g.exe)
    toast(tr('“{0}” removed from the games', g.title))
  }
  function context(e: MouseEvent, g: Title) {
    picked = g.exe
    const now = profileOf(g.exe).id
    openMenu(e, [
      ...profiles().map((p) => ({ icon: p.id === now ? 'fa-solid fa-circle-check' : 'fa-regular fa-circle', name: nameOf(p), run: () => assign(g, p.id) })),
      null,
      { icon: 'fa-solid fa-plus', name: tr('New profile for this game'), run: () => own(g) },
      ...(g.steam ? [] : [null, { icon: 'fa-solid fa-trash', name: tr('Remove from the games'), bad: true, run: () => remove(g) }]),
    ])
  }
</script>

<div class="page">
  <div class="left">
    {#if pc.game}
      <button class="now" onclick={() => { query = ''; picked = playing?.exe ?? '' }}>
        <i class="fa-solid fa-gamepad"></i><b>{pc.game.title}</b><span>{tr('running for')} {time}{tr(', profile')} {pc.game.profile}</span>
      </button>
    {/if}
    <div class="row">
      <input class="grow" type="search" placeholder={tr('Search a game')} aria-label={tr('Search a game')} bind:value={query} />
      <button onclick={() => (adding = true)}>{tr('Add from the PC…')}</button>
    </div>
    <div class="games">
      {#each shown as g (g.exe)}
        <button class="game" aria-pressed={g.exe === game?.exe} title={g.title} onclick={() => (picked = g.exe)} oncontextmenu={(e) => context(e, g)}>
          {#if g.cover}<img src={cover(g.exe)} alt="" loading="lazy" draggable="false" />{:else}<span class="none"><i class="fa-solid fa-gamepad"></i></span>{/if}
          <span class="name">{g.title}</span>
          <small class={{ own: profileOf(g.exe).id !== 'default' }}>{nameOf(profileOf(g.exe))}</small>
        </button>
      {/each}
    </div>
    {#if !shown.length}<p role="status">{!steam.games ? tr('Looking for games…') : query ? tr('No game with this name.') : tr('No Steam games on this PC. Add others with “Add from the PC…”.')}</p>{/if}
  </div>
  {#if game && profile}
    <aside class="fields">
      <div class="head">
        {#if game.cover}<img src={cover(game.exe)} alt="" draggable="false" />{/if}
        <div><h2>{game.title}</h2><small>{game.exe}</small></div>
      </div>
      <label for="gprofile">{tr('Profile')}</label>
      <select id="gprofile" value={profile.id} onchange={(e) => assign(game, e.currentTarget.value)}>
        {#each profiles() as p (p.id)}<option value={p.id}>{nameOf(p)}</option>{/each}
      </select>
      <dl>
        <dt>{tr('On the phone')}</dt>
        <dd>{profile.page ? tr('Opens “{0}”', profile.page) : tr('The page doesn’t change')}</dd>
        {#each moments as [key, title] (key)}
          <dt>{title}</dt>
          {#each profile[key] ?? [] as step, n (n)}<dd><i class={iconOf(step)}></i>{describe(step)}</dd>{:else}<dd>{tr('Nothing')}</dd>{/each}
        {/each}
      </dl>
      <button onclick={() => onprofile(profile.id)}>{tr('Edit the profile')}</button>
      {#if profile.id === 'default' || profile.games.length > 1}<button onclick={() => own(game)}>{tr('New profile for this game')}</button>{/if}
    </aside>
  {/if}
</div>

{#if adding}<ProgramPicker onclose={() => (adding = false)} onpick={add} />{/if}

<style>
  .page { width: 100%; max-width: 1180px; display: grid; grid-template-columns: minmax(0, 1fr) 270px; gap: 18px; align-items: start; }
  .left { display: grid; gap: 14px; }
  .now { height: auto; min-height: 44px; display: flex; align-items: center; gap: 10px; text-align: left; background: var(--s1); }
  .now i { color: var(--gold); }
  .now b { font-weight: 600; }
  .now span, small { color: var(--dim); }
  .games { display: grid; grid-template-columns: repeat(auto-fill, minmax(112px, 1fr)); gap: 10px; }
  .games .game { height: auto; min-width: 0; padding: 6px 6px 8px; background: var(--s1); display: grid; gap: 2px; text-align: left; align-content: start; }
  .games .game:hover { background: var(--s2); }
  .games [aria-pressed='true'] { outline: 2px solid var(--gold); }
  .game img, .none { width: 100%; aspect-ratio: 2 / 3; object-fit: cover; border-radius: 5px; background: var(--s2); margin-bottom: 4px; }
  .none { display: grid; place-items: center; font-size: 26px; color: var(--dim); }
  .name, .game small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  small { font-size: 12px; }
  .own { color: var(--gold); }
  aside { position: sticky; top: 0; background: var(--s1); border-radius: var(--r); padding: 16px; max-height: calc(100vh - 56px); overflow-y: auto; }
  .head { display: flex; gap: 12px; align-items: center; margin-bottom: 4px; }
  .head img { width: 56px; border-radius: 4px; }
  .head div { min-width: 0; overflow-wrap: anywhere; }
  .head h2 { font-size: 16px; }
  dl { display: grid; gap: 4px; margin: 6px 0; }
  dt { color: var(--dim); font-size: 12px; margin-top: 6px; }
  dd { margin: 0; overflow-wrap: anywhere; }
  dd i { width: 22px; color: var(--blue); font-size: 13px; }
</style>
