<script lang="ts">
  import { tr } from '../tr'
  import { onDestroy } from 'svelte'
  import Desk from './Desk.svelte'
  import { desk, read, save } from './monitors.svelte'
  import Walls from './Walls.svelte'

  read()
  const timer = setInterval(read, 2000)
  onDestroy(() => clearInterval(timer))
  const tabs = [['wallpapers', tr('Wallpapers')], ['arrangement', tr('Arrangement')]] as const
  let tab = $state<(typeof tabs)[number][0]>('wallpapers')
</script>

<section>
  <header><h1>{tr('Screens')}</h1></header>
  <div class="tabs">
    {#each tabs as [id, name] (id)}<button aria-pressed={tab === id} onclick={() => (tab = id)}>{name}</button>{/each}
  </div>
  {#if !desk.now?.monitors.length}<p role="status">{tr('Reading the screens…')}</p>
  {:else if tab === 'wallpapers'}<Walls />
  {:else}
    <Desk />
    <h2>Mouse</h2>
    <article class="rows">
      <label>
        <i class="fa-solid fa-arrow-pointer"></i>
        <span><b>{tr('The pointer crosses between screens at the same height')}</b><small role="status">
          {#if desk.now.mouse === 'game'}{tr('Paused: a game is running. It resumes by itself when you close it.')}
          {:else if desk.now.mouse === 'one'}{tr('More than one screen is needed.')}
          {:else if desk.now.mouse === 'failed'}<em>{tr('Windows refused the correction. Turn it off and on again.')}</em>
          {:else}{tr('While a game is running only this feature stops. If Little Big Mouse is still open, close it.')}{/if}
        </small></span>
        <input class="sw" type="checkbox" role="switch" bind:checked={desk.now.settings.mouse} onchange={save} />
      </label>
    </article>
  {/if}
</section>

<style>
  em { font-style: normal; color: var(--bad); }
</style>
