<script lang="ts">
  import { tr } from '../tr'
  import Apps from './Apps.svelte'
  import Hours from './Hours.svelte'
  import Library from './Library.svelte'
  import { look, names } from './play.svelte'

  look()
  $effect(names)
  let tab = $state<'games' | 'apps' | 'hours'>('games')
</script>

<section>
  <header><h1>{tr('Games and apps')}</h1></header>
  <div class="tabs">
    <button aria-pressed={tab === 'games'} onclick={() => (tab = 'games')}>{tr('Games')}</button>
    <button aria-pressed={tab === 'apps'} onclick={() => (tab = 'apps')}>{tr('Apps')}</button>
    <button aria-pressed={tab === 'hours'} onclick={() => (tab = 'hours')}>{tr('Time#spent')}</button>
  </div>
  {#if tab === 'games'}<Library />
  {:else if tab === 'apps'}<Apps />
  {:else}<Hours />{/if}
</section>
