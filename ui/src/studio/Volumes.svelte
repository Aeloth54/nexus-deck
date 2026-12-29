<script lang="ts">
  import { tr } from '../tr'
  import { tick } from 'svelte'
  import Icon from '../Icon.svelte'
  import { mute, pc, playFrom, toast } from '../link.svelte'
  import { openMenu, type Entry } from './context.svelte'
  import Habits from './Habits.svelte'
  import IconPicker from './IconPicker.svelte'
  import Level from './Level.svelte'
  import ProgramPicker, { type Program } from './ProgramPicker.svelte'
  import { api, commit, studio } from './store.svelte'

  const speaker = 'fa-solid fa-volume-high'
  const categories = $derived(studio.config?.audio_categories ?? {})
  const groups = $derived(Object.keys(categories).filter((id) => id !== 'master' && id !== 'mic'))
  let chosen = $state<string | null>(null)
  // On undo the open group may disappear.
  const open = $derived(chosen && groups.includes(chosen) ? chosen : null)
  let adding = $state(false)
  let painting = $state<string | null>(null)

  const members = (id: string) => [...new Set(categories[id].targets.split(',').map((t) => t.trim().replaceAll('"', '').toLowerCase()).filter(Boolean))]
  /** The games found automatically: they have a volume but no group names them. */
  const found = $derived.by(() => {
    const named = new Set(groups.flatMap(members))
    return Object.keys(pc.volumes).filter((v) => v.startsWith('app:')).map((v) => v.slice(4)).filter((exe) => !named.has(exe))
  })
  const automatic = (id: string) => (id === 'games' ? found : [])
  const active = (exe: string) => pc.volumes[`app:${exe}`]?.active
  const count = (id: string) => {
    const all = [...members(id), ...automatic(id)]
    const on = all.filter(active).length
    const tail = on ? `, ${on} ${on === 1 ? tr('active') : tr('active#many')}` : ''
    return (all.length === 1 ? tr('1 app') : tr('{0} apps', all.length)) + tail
  }

  const now = $derived(open ? automatic(open).filter(active) : [])
  const later = $derived(open ? automatic(open).filter((exe) => !active(exe)).sort((a, b) => nameOf(a).localeCompare(nameOf(b))) : [])

  let programs = $state<Program[]>([])
  let icons = $state<Record<string, string>>({})
  const program = (exe: string) => programs.find((p) => p.exe === exe)
  function nameOf(exe: string) {
    const bare = exe.replace(/\.exe$/, '')
    return program(exe)?.name ?? bare[0].toUpperCase() + bare.slice(1)
  }
  const asked = new Set<string>()
  // Names and icons are only needed inside a group; if missing the file name is shown.
  $effect(() => {
    if (open && !asked.has('')) {
      asked.add('')
      api<Program[]>('programs').then((all) => (programs = all)).catch(() => asked.delete(''))
    }
  })
  $effect(() => {
    if (!open) return
    for (const exe of members(open)) {
      const p = program(exe)
      if (!p || p.game || asked.has(exe)) continue
      asked.add(exe)
      api<{ icon: string }>('icon', 'POST', { path: p.path }).then((a) => (icons[exe] = a.icon)).catch(() => {})
    }
  })

  function setApps(id: string, list: string[]) {
    categories[id].targets = [...new Set(list)].join(', ')
    commit()
  }
  function take(exe: string) {
    setApps(open!, members(open!).filter((a) => a !== exe))
  }
  async function enter(id: string, rename = false) {
    chosen = id
    await tick()
    if (rename) document.querySelector<HTMLInputElement>('#gname')?.select()
  }
  function create() {
    let n = 1
    while (categories[`group${n}`]) n++
    studio.config!.audio_categories = { ...categories, [`group${n}`]: { name: tr('New group'), icon: speaker, targets: '' } }
    commit()
    enter(`group${n}`, true)
  }
  function drop(id: string) {
    delete studio.config!.audio_categories[id]
    commit()
    toast(tr('Group deleted. Ctrl+Z brings it back.'))
  }

  const silence = (id: string): Entry => {
    const muted = pc.volumes[id]?.muted
    return { icon: `fa-solid ${muted ? 'fa-volume-high' : 'fa-volume-xmark'}`, name: muted ? tr('Unmute') : tr('Mute'), off: !pc.volumes[id], run: () => mute(id) }
  }
  function groupMenu(e: MouseEvent, id: string) {
    openMenu(e, [
      ...(open ? [] : [{ icon: 'fa-solid fa-folder-open', name: tr('Open'), run: () => enter(id) }]),
      silence(id),
      null,
      { icon: 'fa-solid fa-pen', name: tr('Rename'), run: () => enter(id, true) },
      { icon: 'fa-solid fa-icons', name: tr('Change icon'), run: () => (painting = id) },
      null,
      { icon: 'fa-solid fa-trash', name: tr('Delete'), bad: true, run: () => drop(id) },
    ])
  }
  function appMenu(e: MouseEvent, exe: string, own: boolean) {
    openMenu(e, [silence(`app:${exe}`), ...(own ? [null, { icon: 'fa-solid fa-xmark', name: tr('Remove from the group'), bad: true, run: () => take(exe) }] : [])])
  }
</script>

{#snippet app(exe: string, own: boolean)}
  <Level
    id="app:{exe}" icon={icons[exe] ?? (own && !program(exe)?.game ? 'fa-solid fa-window-maximize' : 'fa-solid fa-gamepad')} name={nameOf(exe)}
    note={[own ? '' : tr('automatic'), active(exe) ? '' : tr('no audio')].filter(Boolean).join(', ')} oncontextmenu={(e) => appMenu(e, exe, own)}
  >
    {#snippet end()}
      {#if own}<button class="quiet" onclick={() => take(exe)} aria-label={tr('Remove {0} from the group', nameOf(exe))}><i class="fa-solid fa-xmark"></i></button>{/if}
    {/snippet}
  </Level>
{/snippet}

{#if open}
  <div class="row head">
    <button class="quiet" onclick={() => (chosen = null)}><i class="fa-solid fa-arrow-left"></i> {tr('Volumes')}</button>
    <button class="pick" onclick={() => (painting = open)} aria-label={tr('Change the icon of {0}', categories[open].name)}><Icon icon={categories[open].icon || speaker} /></button>
    <input id="gname" class="grow" value={categories[open].name} aria-label={tr('Group name')} oninput={(e) => { categories[open].name = e.currentTarget.value; commit() }} />
    <button class="bad" onclick={() => drop(open)}><i class="fa-solid fa-trash"></i> {tr('Delete')}</button>
  </div>
  <ol><Level id={open} icon={categories[open].icon || speaker} name={tr('Whole group')} note={count(open)} oncontextmenu={(e) => groupMenu(e, open)} /></ol>
  {#if members(open).length || now.length}
    <ol>
      {#each members(open) as exe (exe)}{@render app(exe, true)}{/each}
      {#each now as exe (exe)}{@render app(exe, false)}{/each}
    </ol>
  {:else if !later.length}<p>{tr('The group is empty. Add the apps to adjust together.')}</p>{/if}
  <button onclick={() => (adding = true)}><i class="fa-solid fa-plus"></i> {tr('Add apps')}</button>
  {#if later.length}
    <details>
      <summary>{tr('Other games found automatically (')}{later.length})</summary>
      <ol>{#each later as exe (exe)}{@render app(exe, false)}{/each}</ol>
    </details>
  {/if}
  <p>{tr('Moving the whole group sets its apps to the same volume.')}</p>
{:else}
  <h2>PC</h2>
  <ol>
    <Level id="master" icon={categories.master?.icon || speaker} name={categories.master?.name || 'Master'} note={tr('Whole PC')} oncontextmenu={(e) => openMenu(e, [silence('master')])} />
    <Level id="mic" icon="fa-solid fa-microphone" name={tr('Microphone')} note={pc.mic ?? undefined} oncontextmenu={(e) => openMenu(e, [silence('mic')])} />
  </ol>
  {#if pc.outputs.length}
    <article class="rows">
      <label><i class="fa-solid fa-headphones"></i><span><b>{tr('Audio output')}</b><small>{tr('Where the PC plays from')}</small></span>
        <select value={pc.outputs.find(([, name]) => name === pc.output)?.[0]} onchange={(e) => playFrom(e.currentTarget.value)}>{#each pc.outputs as [id, name] (id)}<option value={id}>{name}</option>{/each}</select></label>
    </article>
  {/if}
  <h2>{tr('Groups of apps')}</h2>
  {#if groups.length}<ol>
    {#each groups as id (id)}
      <Level {id} icon={categories[id].icon || speaker} name={categories[id].name} note={count(id)} onopen={() => enter(id)} oncontextmenu={(e) => groupMenu(e, id)}>
        {#snippet end()}<button class="quiet" onclick={() => enter(id)} aria-label={tr('Open {0}', categories[id].name)}><i class="fa-solid fa-chevron-right"></i></button>{/snippet}
      </Level>
    {/each}
  </ol>{:else}<p>{tr('A group moves the volume of several apps together, such as the games or the calls.')}</p>{/if}
  <button onclick={create}><i class="fa-solid fa-plus"></i> {tr('New group')}</button>
  <Habits />
{/if}

{#if adding && open}<ProgramPicker onclose={() => (adding = false)} onpick={(p) => p.exe && setApps(open, [...members(open), p.exe])} />{/if}
{#if painting}<IconPicker value={categories[painting].icon} onclose={() => (painting = null)} onpick={(icon) => { categories[painting!].icon = icon; commit() }} />{/if}

<style>
  ol { list-style: none; padding: 0; background: var(--s1); border-radius: var(--r); }
  .head { width: 100%; max-width: var(--wide); }
  .pick { width: 40px; height: 40px; padding: 0; display: grid; place-items: center; font-size: 18px; color: var(--blue); }
  #gname { font-weight: 600; font-size: 16px; }
  summary { cursor: pointer; color: var(--dim); margin-bottom: 10px; }
</style>
