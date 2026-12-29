<script lang="ts">
  import { locale, tr } from '../tr'
  // The profile of the chosen game: the phone's page and the actions.
  import { toast } from '../link.svelte'
  import Action from './Action.svelte'
  import { openMenu } from './context.svelte'
  import Modal from './Modal.svelte'
  import { describe, drop, edit, iconOf, moments, nameOf, profileOf, titles, type Moment, type Profile, type Step, type Title } from './play.svelte'
  import { commit, pageNames, studio } from './store.svelte'

  let { game, profile }: { game: Title; profile: Profile } = $props()
  const fixed = $derived(profile.id === 'default')
  const others = $derived(titles().filter((g) => g.exe !== game.exe && profileOf(g.exe).id === profile.id))

  // --- Actions
  let editing = $state<{ key: Moment; n: number } | null>(null)
  /** A new action enters the profile once something is chosen for it. */
  let fresh = $state<Step | null>(null)
  const step = $derived(fresh ?? (editing && profile[editing.key]?.[editing.n]))
  let carried = $state<{ key: Moment; n: number } | null>(null)
  let over = $state<{ key: Moment; n: number } | null>(null)

  function add(key: Moment) {
    fresh = { type: '', value: '' }
    editing = { key, n: -1 }
  }
  function done() {
    const [at, made] = [editing, $state.snapshot(fresh)]
    editing = fresh = null
    if (at && made?.type) edit(profile.id, (p) => p[at.key].push(made as Step))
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

  function remove() {
    const name = nameOf(profile)
    drop(profile.id)
    toast(tr('Profile “{0}” deleted: its games use the default one', name))
  }
  const wait = (ms?: number) => ((ms ?? 0) / 1000).toLocaleString(locale)
</script>

<p>
  {#if fixed}{tr('For all the games without a profile of their own.')}
  {:else if others.length}{tr('Also used by {0}.', others.map((g) => g.title).join(', '))}{/if}
</p>
{#if !fixed}
  <label for="pname">{tr('Name of the profile')}</label>
  <input id="pname" value={profile.name} oninput={(e) => { const name = e.currentTarget.value; edit(profile.id, (p) => (p.name = name)) }} />
{/if}
<label for="ppage">{tr('On the phone it opens')}</label>
<select id="ppage" value={profile.page ?? ''} onchange={(e) => { const page = e.currentTarget.value; edit(profile.id, (p) => (p.page = page)) }}>
  <option value="">{tr('No page')}</option>
  {#each pageNames() as name (name)}<option value={name}>{name}</option>{/each}
  {#if profile.page && !studio.config?.pages[profile.page]}<option value={profile.page}>{profile.page}{tr(', no longer exists')}</option>{/if}
</select>
  {#each moments as [key, title] (key)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="col" ondragover={(e) => hover(e, key, profile[key]?.length ?? 0)} ondrop={(e) => release(e, key, profile[key]?.length ?? 0)}>
      <h3>{title}</h3>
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
{#if !fixed}<button class="quiet bad" onclick={remove}><i class="fa-solid fa-trash"></i> {tr('Delete the profile')}</button>{/if}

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
  p { font-size: 12.5px; }
  p:empty { display: none; }
  .col { display: grid; gap: 6px; align-content: start; min-width: 0; margin-top: 10px; }
  h3 { font-size: 13px; font-weight: 600; }
  .step { display: grid; grid-template-columns: minmax(0, 1fr) 30px; border-radius: 7px; background: var(--s2); }
  .step .what { background: none; display: flex; align-items: center; gap: 10px; text-align: left; min-width: 0; height: 38px; }
  .what i { width: 18px; color: var(--blue); flex: none; }
  .what span { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .step .quiet { height: 38px; }
  small { color: var(--dim); white-space: nowrap; }
  .before { box-shadow: 0 -4px 0 -1px var(--gold); }
  .col .add { background: none; color: var(--dim); border: 1px dashed var(--s3); height: 38px; }
  .form { overflow-y: auto; align-content: start; flex: 1; }
</style>
