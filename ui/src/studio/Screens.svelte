<script lang="ts">
  import { tr } from '../tr'
  import { onDestroy } from 'svelte'
  import Desk from './Desk.svelte'
  import { desk, read, save } from './monitors.svelte'
  import Walls from './Walls.svelte'

  read()
  const timer = setInterval(read, 2000)
  onDestroy(() => clearInterval(timer))
  const tabs = [['wallpapers', tr('Wallpapers')], ['arrangement', tr('Arrangement')], ['mouse', 'Mouse']] as const
  let tab = $state<(typeof tabs)[number][0]>('wallpapers')
</script>

<section>
  <h1>{tr('Screens')}</h1>
  <div class="tabs">
    {#each tabs as [id, name] (id)}<button aria-pressed={tab === id} onclick={() => (tab = id)}>{name}</button>{/each}
  </div>
  {#if !desk.now?.monitors.length}<p role="status">{tr('Reading the screens…')}</p>
  {:else if tab === 'wallpapers'}<Walls />
  {:else if tab === 'arrangement'}<Desk />
  {:else}
    <article class="fields">
      <label class="check"><input type="checkbox" bind:checked={desk.now.settings.mouse} onchange={save} /> {tr('The pointer crosses between screens at the same height')}</label>
      <p role="status">
        {#if desk.now.mouse === 'game'}{tr('Paused: a game is running. It resumes by itself when you close it.')}
        {:else if desk.now.mouse === 'one'}{tr('More than one screen is needed.')}
        {:else if desk.now.mouse === 'failed'}<span class="bad">{tr('Windows refused the correction. Turn it off and on again.')}</span>
        {:else}{tr('While a game is running only this feature stops. If Little Big Mouse is still open, close it.')}{/if}
      </p>
    </article>
  {/if}
</section>

<style>
  article { background: var(--s1); border-radius: var(--r); padding: 16px; }
  .tabs { display: flex; gap: 6px; }
  .tabs button { background: none; color: var(--dim); font-weight: 500; }
  .tabs [aria-pressed='true'] { background: var(--s2); color: var(--gold); }
</style>
