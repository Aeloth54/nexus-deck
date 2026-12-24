<script lang="ts">
  import { tr } from '../tr'
  // A volume row: icon, name, slider and mute.
  import type { Snippet } from 'svelte'
  import Icon from '../Icon.svelte'
  import { dragVolume, endDrag, mute, pc } from '../link.svelte'

  interface Props {
    id: string
    icon: string
    name: string
    note?: string
    onopen?: () => void
    oncontextmenu: (e: MouseEvent) => void
    end?: Snippet
  }
  let { id, icon, name, note, onopen, oncontextmenu, end }: Props = $props()
  const volume = $derived(pc.volumes[id])
  // With the app closed and no value chosen it starts from 100, as Windows does.
  const level = $derived(volume?.level ?? 100)
</script>

<li class={{ off: !volume?.active, muted: volume?.muted }} {oncontextmenu}>
  <span class="icon"><Icon {icon} /></span>
  {#if onopen}<button class="name" onclick={onopen}><b>{name}</b>{#if note}<small title={note}>{note}</small>{/if}</button>
  {:else}<div class="name"><b>{name}</b>{#if note}<small title={note}>{note}</small>{/if}</div>{/if}
  <input
    type="range" min="0" max="100" value={level} disabled={!volume} aria-label={tr('Volume of {0}', name)}
    oninput={(e) => dragVolume(id, +e.currentTarget.value)} onchange={() => endDrag(id)} onblur={() => endDrag(id)}
  />
  <span class="value">{volume?.level ?? '–'}</span>
  <button class="quiet mute" disabled={!volume} onclick={() => mute(id)} aria-pressed={volume?.muted ?? false} aria-label={tr('Mute {0}', name)}>
    <i class="fa-solid {volume?.muted ? 'fa-volume-xmark' : 'fa-volume-high'}"></i>
  </button>
  <span class="end">{@render end?.()}</span>
</li>

<style>
  li { display: grid; grid-template-columns: 24px minmax(120px, 200px) minmax(0, 1fr) 30px 34px 34px; gap: 14px; align-items: center; min-height: 56px; padding: 6px 12px 6px 16px; }
  li + :global(li) { border-top: 1px solid var(--bg); }
  .icon { font-size: 20px; color: var(--blue); display: grid; place-items: center; }
  li .name { height: 44px; padding: 0; background: none; display: grid; align-content: center; text-align: left; min-width: 0; }
  button.name:hover b { color: var(--gold); }
  b { font-weight: 500; }
  b, small { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  small { color: var(--dim); font-size: 12px; }
  input { width: 100%; }
  .value { text-align: right; font-variant-numeric: tabular-nums; }
  .mute, .end :global(button) { width: 34px; padding: 0; }
  .off .icon, .off .value { color: var(--dim); }
  .muted .mute { color: var(--bad); }
  .muted input { opacity: 0.4; }
</style>
