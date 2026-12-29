<script lang="ts">
  import { tr } from './tr'
  import { clock } from './clock.svelte'
  import { pc } from './link.svelte'

  // It changes once a minute: the rest of the time nothing is redrawn.
  const time = $derived.by(() => {
    const minutes = Math.max(0, Math.floor((clock.now - pc.gameSince) / 60_000))
    return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`
  })
  const profile = $derived(/^(predefinito|default)$/i.test(pc.game?.profile ?? '') ? tr('Default').toLowerCase() : pc.game?.profile)
</script>

{#if pc.game}
  <div class="game">
    {#if pc.game.cover}<img src="/image/{pc.game.cover}" alt="" draggable="false" />{/if}
    <div class="text">
      <b>{pc.game.title}</b>
      <span class="time">{time}</span>
      <span>{tr('Profile')} {profile}</span>
    </div>
  </div>
{:else}
  <div class="game none"><i class="fa-solid fa-gamepad"></i><span>{tr('No game is running')}</span></div>
{/if}

<style>
  .game { height: 100%; display: flex; align-items: center; gap: 14px; padding: 10px 14px; overflow: hidden; }
  img { height: 100%; aspect-ratio: 2 / 3; object-fit: cover; border-radius: 6px; flex: none; }
  .text { min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  b { font-size: 18px; font-weight: 650; line-height: 1.15; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .time { font-size: 15px; font-weight: 600; color: var(--gold); font-variant-numeric: tabular-nums; }
  span { font-size: 11px; color: var(--dim); overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .none { flex-direction: column; justify-content: center; gap: 6px; }
  .none i { font-size: 24px; color: var(--s3); }
</style>
