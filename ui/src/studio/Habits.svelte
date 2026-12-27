<script lang="ts">
  import { tr } from '../tr'
  // What the volumes do by themselves.
  import { api, attempt, studio } from './store.svelte'

  interface Sound { remember: boolean; hush: boolean; voices: string; quiet: string[]; to: number }
  let s = $state<Sound | null>(null)
  api<Sound>('sound').then((n) => (s = n), () => {})
  const categories = $derived(studio.config?.audio_categories ?? {})
  const groups = $derived(Object.keys(categories).filter((id) => id !== 'master' && id !== 'mic'))
  const change = () => attempt(api('sound', 'PUT', s))
  function choose(id: string, on: boolean) {
    s!.quiet = groups.filter((g) => (g === id ? on : s!.quiet.includes(g)))
    change()
  }
</script>

{#if s && groups.length}
  <article class="rows">
    <label><span><b>{tr('Remember the volume of each app')}</b><small>{tr('It stays the same on every output, and when the app or the PC starts again')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.remember} onchange={change} /></label>
    <label><span><b>{tr('Lower the music when someone talks in a call')}</b><small>{tr('It comes back when they stop')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.hush} onchange={change} /></label>
    {#if s.hush}
      <label><span><b>{tr('Whose voices')}</b><small>{tr('The group with the apps you use for calls')}</small></span>
        <select bind:value={s.voices} onchange={change}>
          {#each groups as id (id)}<option value={id}>{categories[id].name}</option>{/each}
        </select>
      </label>
      <div class="what"><b>{tr('What goes down')}</b>
        <span class="many">
          {#each groups.filter((g) => g !== s!.voices) as id (id)}<button aria-pressed={s.quiet.includes(id)} onclick={() => choose(id, !s!.quiet.includes(id))}>{categories[id].name}</button>{/each}
        </span>
      </div>
      <label><span><b>{tr('How much is left')}</b><small>{tr('Of the volume it had')}</small></span><input type="range" min="0" max="80" step="5" bind:value={s.to} onchange={change} /><i>{s.to}%</i></label>
    {/if}
  </article>
{/if}

<style>
  article { background: var(--s1); border-radius: var(--r); }
  .what { display: flex; align-items: center; justify-content: space-between; gap: 24px; padding: 13px 18px; }
  .many { display: flex; flex-wrap: wrap; gap: 6px; justify-content: flex-end; }
  .many [aria-pressed='true'] { background: var(--gold); color: #1b1508; }
  i { width: 40px; text-align: right; font-style: normal; font-variant-numeric: tabular-nums; }
</style>
