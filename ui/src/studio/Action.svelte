<script lang="ts">
  import { tr } from '../tr'
  import Self from './Action.svelte'
  import { actions, systems } from './catalog'
  import type { HomeEntity } from './home.svelte'
  import HomeAction from './HomeAction.svelte'
  import Needs from './Needs.svelte'
  import ProgramPicker, { type Program } from './ProgramPicker.svelte'
  import { pc, type SceneName } from '../link.svelte'
  import { api, attempt, commit, pageNames } from './store.svelte'

  // `target`: the button itself, or an action inside the button, which uses shorter names.
  let { target, inner = false, deep = false, onapp, onhome, onscene }: { target: any; inner?: boolean; deep?: boolean; onapp?: (p: Program) => void; onhome?: (e: HomeEntity) => void; onscene?: (s: SceneName) => void } = $props()
  const [T, V] = $derived(inner ? ['type', 'value'] : ['actionType', 'actionValue'])
  const id = $props.id()
  const kind = $derived<string>(target[T] ?? '')
  const value = $derived<string>(target[V] ?? '')
  let sets = $state<{ id: string; name: string }[]>([])
  $effect(() => {
    if (kind === 'wallpapers') api('screens').then((s) => (sets = s.settings.sets), () => {})
  })
  let programs = $state(false)
  let record = $state(false)

  function set(v: string) {
    target[V] = v
    commit()
  }
  function change(next: string) {
    target[T] = next
    target[V] = next === 'system' ? 'lock' : next === 'wallpapers' ? 'next' : ''
    if (next === 'sequence') target.steps ??= []
    commit()
  }
  async function pick(kind: 'program' | 'folder') {
    const path = (await attempt(api<{ path: string | null }>(`choose/${kind}`, 'POST')))?.path
    if (path) set(path)
  }
  const special: Record<string, string> = { ' ': 'space', Escape: 'esc', ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right', '+': 'plus', PageUp: 'pageup', PageDown: 'pagedown' }
  function listen(e: KeyboardEvent) {
    if (!record || e.key === 'Tab') return
    e.preventDefault()
    e.stopPropagation()
    if (['Control', 'Shift', 'Alt', 'Meta', 'AltGraph'].includes(e.key)) return
    // The physical key: with Shift held "1" stays 1 and doesn't become "!".
    const physical = e.code.match(/^(?:Key|Digit)(.)$/)?.[1]
    const key = (physical ?? special[e.key] ?? e.key).toLowerCase()
    set([e.ctrlKey && 'ctrl', e.shiftKey && 'shift', e.altKey && 'alt', e.metaKey && 'win', key].filter(Boolean).join('+'))
    record = false
  }
  function home(e: HomeEntity) {
    // The earlier command was for the other item.
    if (e.id !== value) target.service = target.data = undefined
    set(e.id)
    onhome?.(e)
  }
</script>

<label for="{id}k">{tr('What it does')}</label>
<select id="{id}k" value={kind} onchange={(e) => change(e.currentTarget.value)}>
  {#if !kind}<option value="">{tr('Choose…')}</option>{/if}
  {#each actions.filter(([a]) => !deep || a === kind || !['sequence', 'change_page'].includes(a)) as [a, name] (a)}<option value={a}>{name}</option>{/each}
  {#if kind && !actions.some(([a]) => a === kind)}<option value={kind}>{kind}</option>{/if}
</select>
{#if kind === 'home_assistant'}<Needs service="home" />{:else if kind === 'obs'}<Needs service="obs" />{:else if kind === 'system' && value.startsWith('spotify_')}<Needs service="spotify" />{/if}

{#if kind === 'exe'}
  <label for="{id}v">{tr('App, file or command')}</label>
  <input id="{id}v" {value} oninput={(e) => set(e.currentTarget.value)} />
  <button class="full" onclick={() => (programs = true)}>{tr('Choose an app…')}</button>
{:else if kind === 'url'}
  <label for="{id}v">{tr('Address')}</label>
  <input id="{id}v" {value} placeholder={tr('example.com')} oninput={(e) => set(e.currentTarget.value)} />
{:else if kind === 'open_folder'}
  <label for="{id}v">{tr('Folder')}</label>
  <div class="row"><input id="{id}v" class="grow" {value} oninput={(e) => set(e.currentTarget.value)} /><button onclick={() => pick('folder')}>{tr('Browse…')}</button></div>
{:else if kind === 'keys'}
  <label for="{id}v">{tr('Shortcut#keys')}</label>
  <div class="row">
    <input id="{id}v" class="grow" {value} placeholder="ctrl+shift+m" oninput={(e) => set(e.currentTarget.value)} />
    <button aria-pressed={record} onclick={() => (record = !record)} onkeydown={listen} onblur={() => (record = false)}>{record ? tr('Press the keys…') : tr('Record')}</button>
  </div>
  <p>{tr('Several shortcuts in a row: separate them with a comma.')}</p>
{:else if kind === 'game_keys'}
  <label for="{id}v">{tr('Keys')}</label>
  <input id="{id}v" {value} placeholder="up right down" oninput={(e) => set(e.currentTarget.value)} />
  <p>{tr('The game gets them as from a real keyboard. Some online games forbid simulated keys.')}</p>
{:else if kind === 'system'}
  <label for="{id}v">{tr('Action')}</label>
  <select id="{id}v" {value} onchange={(e) => set(e.currentTarget.value)}>
    {#each systems.filter(([s]) => !deep || s === value || s !== 'spotify_recent') as [s, name] (s)}<option value={s}>{name}</option>{/each}
    {#if !systems.some(([s]) => s === value)}<option {value}>{value}{tr(', not available yet')}</option>{/if}
  </select>
{:else if kind === 'change_page'}
  <label for="{id}v">{tr('Page')}</label>
  <select id="{id}v" {value} onchange={(e) => set(e.currentTarget.value)}>
    <option value="">{tr('Choose…')}</option>
    {#each pageNames() as p (p)}<option value={p}>{p}</option>{/each}
  </select>
{:else if kind === 'scene'}
  <label for="{id}v">{tr('Scene')}</label>
  <select id="{id}v" {value} onchange={(e) => { set(e.currentTarget.value); const s = pc.scenes.list.find((s) => s.id === value); if (s) onscene?.(s) }}>
    <option value="">{tr('Choose…')}</option>
    {#each pc.scenes.list as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
    {#if value && !pc.scenes.list.some((s) => s.id === value)}<option {value}>{tr('Scene that no longer exists')}</option>{/if}
  </select>
  <p>{tr('They are saved in Scenes.')}</p>
{:else if kind === 'wallpapers'}
  <label for="{id}v">{tr('Wallpapers')}</label>
  <select id="{id}v" {value} onchange={(e) => set(e.currentTarget.value)}>
    <option value="next">{tr('Next pictures')}</option>
    {#each sets as s (s.id)}<option value={s.id}>{tr('Switch to')} {s.name}</option>{/each}
    {#if value !== 'next' && !sets.some((s) => s.id === value)}<option {value}>{tr('Group that no longer exists')}</option>{/if}
  </select>
  <p>{tr('Groups are created in Screens.')}</p>
{:else if kind === 'home_assistant'}
  <HomeAction {target} {value} onpick={home} />
{:else if kind === 'obs'}
  <label for="{id}v">{tr('Command')}</label>
  <input id="{id}v" {value} list="{id}o" placeholder={tr('SetCurrentProgramScene:Game')} oninput={(e) => set(e.currentTarget.value)} />
  <datalist id="{id}o">
    {#each ['ToggleRecord', 'ToggleRecordPause', 'ToggleStream', 'ToggleReplayBuffer', 'SaveReplayBuffer', 'ToggleVirtualCam', 'SetCurrentProgramScene:', 'ToggleInputMute:'] as o (o)}<option value={o}></option>{/each}
  </datalist>
{:else if kind === 'sequence' || kind === 'action_chain'}
  <ol>
    {#each target.steps ?? [] as step, n (n)}
      <li>
        <Self target={step} inner deep />
        <label for="{id}w{n}">{tr('Then wait (milliseconds)')}</label>
        <input id="{id}w{n}" type="number" min="0" max="60000" step="100" value={step.delay ?? 0} onchange={(e) => { step.delay = +e.currentTarget.value; commit() }} />
        <button class="quiet" onclick={() => { target.steps.splice(n, 1); commit() }}>{tr('Remove this step')}</button>
      </li>
    {/each}
  </ol>
  <button class="full" onclick={() => { (target.steps ??= []).push({ type: 'exe', value: '', delay: 0 }); commit() }}>{tr('Add a step')}</button>
{:else if kind && kind !== 'cycle_audio_device'}
  <label for="{id}v">{kind === 'type_text' ? tr('Text') : tr('Command')}</label>
  <textarea id="{id}v" rows="3" {value} oninput={(e) => set(e.currentTarget.value)}></textarea>
{/if}

{#if programs}
  <ProgramPicker onclose={() => (programs = false)} onpick={(p) => { set(p.path); onapp?.(p) }} />
{/if}

<style>
  ol { list-style: none; padding: 0; display: grid; gap: 10px; }
  li { display: grid; gap: 6px; padding: 10px; border-radius: 8px; background: var(--bg); }
</style>
