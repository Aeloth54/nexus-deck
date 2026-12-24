<script lang="ts">
  import { locale, tr } from '../tr'
  // One profile at a time: the phone's page and the actions.
  import { tick } from 'svelte'
  import { toast } from '../link.svelte'
  import Action from './Action.svelte'
  import { openMenu } from './context.svelte'
  import Modal from './Modal.svelte'
  import { assign, cover, create, describe, drop, edit, iconOf, moments, nameOf, profileOf, profiles, titles, type Moment, type Profile } from './play.svelte'
  import { commit, pageNames, studio } from './store.svelte'

  let { picked = $bindable() }: { picked: string } = $props()
  const profile = $derived(profiles().find((p) => p.id === picked) ?? profiles()[0])
  const fixed = $derived(profile.id === 'default')
  const members = $derived(fixed ? [] : titles().filter((g) => profileOf(g.exe).id === profile.id))
  const others = $derived(titles().filter((g) => profileOf(g.exe).id !== profile.id))

  // --- Actions
  let editing = $state<{ key: Moment; n: number } | null>(null)
  const step = $derived(editing && profile[editing.key]?.[editing.n])
  let carried = $state<{ key: Moment; n: number } | null>(null)
  let over = $state<{ key: Moment; n: number } | null>(null)

  function add(key: Moment) {
    edit(profile.id, (p) => p[key].push({ type: '', value: '' }))
    editing = { key, n: profile[key].length - 1 }
  }
  /** Closed without choosing anything, the new action doesn't stay. */
  function done() {
    const at = editing
    editing = null
    if (at && !profile[at.key]?.[at.n]?.type) cut(at.key, at.n)
  }
  const cut = (key: Moment, n: number) => edit(profile.id, (p) => p[key].splice(n, 1))
  function move(from: { key: Moment; n: number }, to: { key: Moment; n: number }) {
    edit(profile.id, (p) => {
      const [s] = p[from.key].splice(from.n, 1)
      p[to.key].splice(from.key === to.key && from.n < to.n ? to.n - 1 : to.n, 0, s)
    })
  }
  function release(e: DragEvent, key: Moment, n: number) {
    e.preventDefault()
    e.stopPropagation()
    if (carried) move(carried, { key, n })
    carried = over = null
  }
  function hover(e: DragEvent, key: Moment, n: number) {
    if (!carried) return
    e.preventDefault()
    e.stopPropagation()
    over = { key, n }
  }
  function stepMenu(e: MouseEvent, key: Moment, n: number) {
    const count = profile[key].length
    openMenu(e, [
      { icon: 'fa-solid fa-pen', name: tr('Edit'), run: () => (editing = { key, n }) },
      { icon: 'fa-solid fa-clone', name: tr('Duplicate'), run: () => edit(profile.id, (p) => p[key].splice(n + 1, 0, $state.snapshot(p[key][n]))) },
      { icon: 'fa-solid fa-arrow-up', name: tr('Move up'), off: n === 0, run: () => move({ key, n }, { key, n: n - 1 }) },
      { icon: 'fa-solid fa-arrow-down', name: tr('Move down'), off: n === count - 1, run: () => move({ key, n }, { key, n: n + 2 }) },
      null,
      { icon: 'fa-solid fa-trash', name: tr('Remove'), bad: true, run: () => cut(key, n) },
    ])
  }

  // --- Profiles
  async function rename(id: string) {
    picked = id
    await tick()
    document.querySelector<HTMLInputElement>('#pname')?.select()
  }
  function remove(p: Profile) {
    drop(p.id)
    toast(tr('Profile “{0}” deleted: its games use the default one', nameOf(p)))
  }
  function context(e: MouseEvent, p: Profile) {
    const first = p.id === 'default'
    openMenu(e, [
      { icon: 'fa-solid fa-pen', name: tr('Rename'), off: first, run: () => rename(p.id) },
      { icon: 'fa-solid fa-clone', name: tr('Duplicate'), run: () => rename(create(tr('{0} copy', nameOf(p)), p)) },
      null,
      { icon: 'fa-solid fa-trash', name: tr('Delete'), bad: true, off: first, run: () => remove(p) },
    ])
  }
  const wait = (ms?: number) => ((ms ?? 0) / 1000).toLocaleString(locale)
</script>

<div class="tabs">
  {#each profiles() as p (p.id)}
    <button aria-pressed={p.id === profile.id} onclick={() => (picked = p.id)} oncontextmenu={(e) => context(e, p)}>{nameOf(p)}</button>
  {/each}
  <button onclick={() => rename(create(tr('New profile')))}><i class="fa-solid fa-plus"></i> {tr('New profile')}</button>
</div>

<article>
  <div class="top fields">
    {#if !fixed}<div><label for="pname">{tr('Name')}</label><input id="pname" value={profile.name} oninput={(e) => { const name = e.currentTarget.value; edit(profile.id, (p) => (p.name = name)) }} /></div>{/if}
    <div>
      <label for="ppage">{tr('On the phone it opens')}</label>
      <select id="ppage" value={profile.page ?? ''} onchange={(e) => { const page = e.currentTarget.value; edit(profile.id, (p) => (p.page = page)) }}>
        <option value="">{tr('No page')}</option>
        {#each pageNames() as name (name)}<option value={name}>{name}</option>{/each}
        {#if profile.page && !studio.config?.pages[profile.page]}<option value={profile.page}>{profile.page}{tr(', no longer exists')}</option>{/if}
      </select>
    </div>
  </div>
  <div class="cols">
    {#each moments as [key, title] (key)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="col" ondragover={(e) => hover(e, key, profile[key]?.length ?? 0)} ondrop={(e) => release(e, key, profile[key]?.length ?? 0)}>
        <h2>{title}</h2>
        {#each profile[key] ?? [] as s, n (n)}
          <div class={['step', { before: over?.key === key && over.n === n }]} ondragover={(e) => hover(e, key, n)} ondrop={(e) => release(e, key, n)}>
            <button
              class="what" draggable="true" ondragstart={(e) => { carried = { key, n }; e.dataTransfer!.effectAllowed = 'move' }} ondragend={() => (carried = over = null)}
              onclick={() => (editing = { key, n })} oncontextmenu={(e) => stepMenu(e, key, n)}
            >
              <i class={iconOf(s)}></i><span>{describe(s)}</span>{#if s.delay}<small>{tr('then')} {wait(s.delay)} s</small>{/if}
            </button>
            <button class="quiet" onclick={() => cut(key, n)} aria-label={tr('Remove {0}', describe(s))}><i class="fa-solid fa-xmark"></i></button>
          </div>
        {/each}
        <button class={['add', { before: carried && over?.key === key && over.n === (profile[key]?.length ?? 0) }]} onclick={() => add(key)}><i class="fa-solid fa-plus"></i> {tr('Add an action')}</button>
      </div>
    {/each}
  </div>
</article>

<article>
  {#if fixed}<p>{tr('For all the games without a profile of their own.')}</p>
  {:else}
    <h2>{tr('Games with this profile')}</h2>
    <div class="members">
      {#each members as g (g.exe)}
        <span class="chip">
          {#if g.cover}<img src={cover(g.exe)} alt="" draggable="false" />{:else}<i class="fa-solid fa-gamepad"></i>{/if}{g.title}
          <button class="quiet" onclick={() => assign(g, 'default')} aria-label={tr('Remove {0}', g.title)}><i class="fa-solid fa-xmark"></i></button>
        </span>
      {/each}
      <select value="" aria-label={tr('Add a game to the profile')} onchange={(e) => { const g = others.find((o) => o.exe === e.currentTarget.value); e.currentTarget.value = ''; if (g) assign(g, profile.id) }}>
        <option value="">{tr('Add a game…')}</option>
        {#each others as g (g.exe)}<option value={g.exe}>{g.title}</option>{/each}
      </select>
    </div>
  {/if}
</article>

{#if editing && step}
  <Modal title={moments.find(([k]) => k === editing!.key)![1]} onclose={done}>
    <div class="fields form">
      <Action target={step} inner deep />
      <label for="swait">{tr('Then wait (seconds)')}</label>
      <input id="swait" type="number" min="0" max="60" step="0.5" value={(step.delay ?? 0) / 1000} onchange={(e) => { step.delay = Math.round(Math.min(60, Math.max(0, e.currentTarget.valueAsNumber || 0)) * 1000); commit() }} />
    </div>
  </Modal>
{/if}

<style>
  .tabs { display: flex; flex-wrap: wrap; gap: 6px; }
  .tabs button { background: none; color: var(--dim); }
  .tabs [aria-pressed='true'] { background: var(--s2); color: var(--tx); }
  article { background: var(--s1); border-radius: var(--r); padding: 16px; display: grid; gap: 16px; }
  .top.fields, .cols { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; }
  .top > div { display: grid; gap: 6px; }
  .col { display: grid; gap: 6px; align-content: start; min-width: 0; }
  .col h2 { margin-bottom: 2px; }
  .step { display: grid; grid-template-columns: minmax(0, 1fr) 30px; border-radius: 7px; background: var(--s2); }
  .step .what { background: none; display: flex; align-items: center; gap: 10px; text-align: left; min-width: 0; height: 38px; }
  .what i { width: 18px; color: var(--blue); flex: none; }
  .what span { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .step .quiet { height: 38px; }
  small { color: var(--dim); white-space: nowrap; }
  .before { box-shadow: 0 -4px 0 -1px var(--gold); }
  .col .add { background: none; color: var(--dim); border: 1px dashed var(--s3); height: 38px; }
  .members { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .chip { display: inline-flex; align-items: center; gap: 8px; height: 40px; padding-left: 6px; border-radius: 7px; background: var(--s2); }
  .chip img { height: 30px; border-radius: 3px; }
  .chip i { padding: 0 4px; color: var(--dim); }
  .form { overflow-y: auto; align-content: start; flex: 1; }
</style>
