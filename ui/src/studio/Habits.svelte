<script lang="ts">
  import { tr } from '../tr'
  // What the volumes do by themselves.
  import { sound } from './kept.svelte'
  import Reading from './Reading.svelte'
  import { studio } from './store.svelte'

  sound.read()
  const s = $derived(sound.now)
  const categories = $derived(studio.config?.audio_categories ?? {})
  const groups = $derived(Object.keys(categories).filter((id) => id !== 'master' && id !== 'mic'))
  const change = sound.save
  function choose(id: string, on: boolean) {
    s!.quiet = groups.filter((g) => (g === id ? on : s!.quiet.includes(g)))
    change()
  }
</script>

<h2>{tr('Automatic')}</h2>
{#if s}
  <article class="rows">
    <label><i class="fa-solid fa-clock-rotate-left"></i><span><b>{tr('Remember the volume of each app')}</b><small>{tr('It stays the same on every output, and when the app or the PC starts again')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={sound.now!.remember} onchange={change} /></label>
    {#if groups.length}<label><i class="fa-solid fa-headset"></i><span><b>{tr('Lower the music when someone talks in a call')}</b><small>{tr('It comes back when they stop')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={sound.now!.hush} onchange={change} /></label>{/if}
    {#if s.hush && groups.length}
      <label class="sub"><span><b>{tr('Whose voices')}</b><small>{tr('The group with the apps you use for calls')}</small></span>
        <select bind:value={sound.now!.voices} onchange={change}>
          {#each groups as id (id)}<option value={id}>{categories[id].name}</option>{/each}
        </select>
      </label>
      <div class="line sub"><span><b>{tr('What goes down')}</b></span>
        <span class="many">
          {#each groups.filter((g) => g !== s!.voices) as id (id)}<button aria-pressed={s.quiet.includes(id)} onclick={() => choose(id, !s!.quiet.includes(id))}>{categories[id].name}</button>{/each}
        </span>
      </div>
      <label class="sub"><span><b>{tr('How much is left')}</b><small>{tr('Of the volume it had')}</small></span><input type="range" min="0" max="80" step="5" bind:value={sound.now!.to} onchange={change} /><i>{s.to}%</i></label>
    {/if}
  </article>
{:else}<Reading why={sound.why} again={sound.read} />{/if}

<style>
  .many { display: flex; flex-wrap: wrap; gap: 6px; justify-content: flex-end; }
  .many [aria-pressed='true'] { background: var(--gold); color: var(--ink); }
  label > i:last-child { width: 40px; text-align: right; font-style: normal; font-variant-numeric: tabular-nums; }
</style>
