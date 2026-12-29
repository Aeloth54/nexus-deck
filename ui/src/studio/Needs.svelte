<!-- A button that uses something not connected yet says so. -->
<script lang="ts">
  import { tr } from '../tr'
  import { api } from './store.svelte'

  let { service }: { service: 'home' | 'spotify' | 'obs' } = $props()
  const names = { home: 'Home Assistant', spotify: 'Spotify', obs: 'OBS' }
  let missing = $state(false)
  $effect(() => {
    const mine = service
    missing = false
    api<{ home: { url: string | null; token: boolean }; spotify: { user: string | null }; obs: { host: string | null } }>('links').then((s) => {
      if (mine === service) missing = !{ home: s.home.url && s.home.token, spotify: s.spotify.user, obs: s.obs.host }[mine]
    }, () => {})
  })
</script>

{#if missing}<p class="bad" role="status">{tr('{0} isn’t connected yet, so this does nothing.', names[service])} <a href="#links/{service}">{tr('Connect it')}</a></p>{/if}
