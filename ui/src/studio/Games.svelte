<script lang="ts">
  import { tr } from '../tr'
  import Apps from './Apps.svelte'
  import Hours from './Hours.svelte'
  import Library from './Library.svelte'
  import { look, names } from './play.svelte'
  import Profiles from './Profiles.svelte'

  look()
  $effect(names)
  let tab = $state<'games' | 'apps' | 'profiles' | 'hours'>('games')
  let profile = $state('default')
</script>

<section>
  <h1>{tr('Games and apps')}</h1>
  <div class="tabs">
    <button aria-pressed={tab === 'games'} onclick={() => (tab = 'games')}>{tr('Games')}</button>
    <button aria-pressed={tab === 'apps'} onclick={() => (tab = 'apps')}>{tr('Apps')}</button>
    <button aria-pressed={tab === 'profiles'} onclick={() => (tab = 'profiles')}>{tr('Game profiles')}</button>
    <button aria-pressed={tab === 'hours'} onclick={() => (tab = 'hours')}>{tr('Time#spent')}</button>
  </div>
  {#if tab === 'games'}<Library onprofile={(id) => { profile = id; tab = 'profiles' }} />
  {:else if tab === 'apps'}<Apps />
  {:else if tab === 'hours'}<Hours />
  {:else}<Profiles bind:picked={profile} />{/if}
</section>

<style>
  .tabs { display: flex; gap: 6px; }
  .tabs button { background: none; color: var(--dim); font-weight: 500; }
  .tabs [aria-pressed='true'] { background: var(--s2); color: var(--gold); }
</style>
