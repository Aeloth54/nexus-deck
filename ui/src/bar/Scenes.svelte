<!-- The scenes: how the last one is going, and the others to start. -->
<script lang="ts">
  import { tr } from '../tr'
  import Icon from '../Icon.svelte'
  import { pc, type Run } from '../link.svelte'
  import { api, attempt } from '../studio/store.svelte'
  import { act, icons, wantIcon } from './host.svelte'

  let { onclose }: { onclose: () => void } = $props()
  const run = $derived(pc.scenes.run)
  const others = $derived(pc.scenes.list.filter((s) => s.id !== run.id))
  $effect(() => run.steps.forEach((s) => s.path && wantIcon(s.path)))

  type Step = Run['steps'][number]
  const kinds: Record<Step['kind'], [string, string]> = {
    window: ['', 'fa-window-maximize'], audio: ['Audio', 'fa-volume-high'], lights: [tr('Brightness'), 'fa-sun'],
    walls: [tr('Wallpapers'), 'fa-image'], page: [tr('Page of the deck'), 'fa-mobile-screen'], home: [tr('Home'), 'fa-house'],
  }
  function said(s: Step) {
    const name = s.name || kinds[s.kind][0]
    if (s.stage === 'opening') return tr('{0} is opening', name)
    if (s.stage === 'missing') return tr('{0} didn’t open', name)
    if (s.stage === 'stuck') return tr('{0} can’t be moved', name)
    if (s.stage === 'failed') return s.kind === 'audio' ? tr('That audio output isn’t connected') : tr('{0}: it didn’t work', name)
    return name
  }
  const marks: Record<Step['stage'], string> = { waiting: 'fa-spinner fa-spin', opening: 'fa-spinner fa-spin', done: 'fa-check', missing: 'fa-triangle-exclamation', stuck: 'fa-triangle-exclamation', failed: 'fa-triangle-exclamation' }
  const start = (id: string, only?: number) => attempt(api('scenes/start', 'POST', { id, only }))
  function back() {
    attempt(api('scenes/back', 'POST'))
    onclose()
  }
</script>

{#if run.id}
  <header><span><Icon icon={run.icon || 'fa-solid fa-clapperboard'} /></span><h2>{run.name}</h2></header>
  <ul aria-live="polite">
    {#each run.steps as s, at (at)}
      <li class={s.stage}>
        <i class="fa-solid {marks[s.stage]} mark"></i>
        {#if s.path && icons[s.path]}<img src={icons[s.path]} alt="" />{:else}<i class="fa-solid {kinds[s.kind][1]} what"></i>{/if}
        <span>{said(s)}</span>
        {#if s.stage === 'missing' && !run.busy}<button onclick={() => start(run.id, at)}>{tr('Try again')}</button>{/if}
      </li>
    {/each}
  </ul>
  {#if run.back}<button class="back" onclick={back}><i class="fa-solid fa-rotate-left"></i> {tr('Put it back as it was before')}</button>{/if}
  <button class="line" onclick={() => start(run.id)}><i class="fa-solid fa-play"></i>{tr('Start it again')}</button>
{/if}
{#each others as s (s.id)}
  <button class="line" onclick={() => start(s.id)}><span class="face"><Icon icon={s.icon || 'fa-solid fa-clapperboard'} /></span>{s.name}</button>
{/each}
{#if !pc.scenes.list.length}<p>{tr('A scene puts windows, volume and brightness back as you like them. They are saved in Nexus, in Scenes.')}</p>{/if}
<button class="line" onclick={() => (onclose(), act({ t: 'studio' }))}><i class="fa-solid fa-gear"></i>{tr('Open the Studio')}</button>

<style>
  header { display: flex; align-items: center; gap: 12px; padding: 8px 10px; }
  header span, .face { color: var(--gold); }
  h2 { font-size: 15px; font-weight: 650; }
  ul { list-style: none; margin: 0; padding: 0 10px; max-height: 50vh; overflow-y: auto; }
  li { display: flex; align-items: center; gap: 10px; min-height: 34px; }
  li span { flex: 1; min-width: 0; padding: 4px 0; line-height: 1.3; overflow-wrap: anywhere; }
  i { width: 16px; text-align: center; }
  .mark { color: var(--blue); }
  .done .mark { color: var(--good, #5fce86); }
  :is(.missing, .stuck, .failed) .mark { color: var(--gold); }
  .what { color: var(--dim); font-size: 13px; }
  img { width: 16px; height: 16px; object-fit: contain; }
  li i, li img, li button { flex: none; }
  li button, .back { height: 28px; padding: 0 12px; border-radius: 7px; background: var(--s2); }
  .back { width: calc(100% - 20px); height: 34px; margin: 8px 10px; }
  :is(li button, .back):hover { background: var(--s3); }
  .line { display: flex; align-items: center; gap: 10px; width: 100%; height: 34px; padding: 0 10px; border-radius: 7px; text-align: left; }
  .line:hover { background: var(--s2); }
  .line i { color: var(--dim); }
  .face { display: grid; place-items: center; width: 16px; }
  p { padding: 6px 10px 10px; font-size: 12px; line-height: 1.4; color: var(--dim); }
</style>
