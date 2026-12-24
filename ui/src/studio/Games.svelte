<script lang="ts">
  import { tr } from '../tr'
  import Library from './Library.svelte'
  import { look, names } from './play.svelte'
  import Profiles from './Profiles.svelte'

  look()
  $effect(names)
  let tab = $state<'games' | 'profiles'>('games')
  let profile = $state('default')
</script>

<section>
  <h1>{tr('Games')}</h1>
  <div class="tabs">
    <button aria-pressed={tab === 'games'} onclick={() => (tab = 'games')}>{tr('Games')}</button>
    <button aria-pressed={tab === 'profiles'} onclick={() => (tab = 'profiles')}>{tr('Profiles')}</button>
  </div>
  {#if tab === 'games'}<Library onprofile={(id) => { profile = id; tab = 'profiles' }} />
  {:else}<Profiles bind:picked={profile} />{/if}
</section>

<style>
  .tabs { display: flex; gap: 6px; }
  .tabs button { background: none; color: var(--dim); font-weight: 500; }
  .tabs [aria-pressed='true'] { background: var(--s2); color: var(--gold); }
</style>
