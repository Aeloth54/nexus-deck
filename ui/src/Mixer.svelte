<script lang="ts">
  import { tr } from './tr'
  import Icon from './Icon.svelte'
  import { confirmVolume, dragVolume, endDrag, mute, openPanel, pc } from './link.svelte'

  // One finger per slider.
  const held = new Map<number, { id: string; y: number; value: number; moved: boolean; timer: number }>()

  function down(e: PointerEvent, id: string, level: number) {
    e.stopPropagation()
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    if ([...held.values()].some((h) => h.id === id)) return
    // Holding a light still opens all its controls, as on the pages.
    const entity = id.startsWith('ha:') && pc.home[id.slice(3)]?.panel ? id.slice(3) : ''
    const open = () => {
      held.delete(e.pointerId)
      navigator.vibrate?.(30)
      openPanel(entity)
    }
    held.set(e.pointerId, { id, y: e.clientY, value: level, moved: false, timer: entity ? window.setTimeout(open, 600) : 0 })
  }
  function move(e: PointerEvent) {
    const from = held.get(e.pointerId)
    if (!from || (!from.moved && Math.abs(from.y - e.clientY) < 8)) return
    from.moved = true
    clearTimeout(from.timer)
    dragVolume(from.id, from.value + ((from.y - e.clientY) / (e.currentTarget as HTMLElement).clientHeight) * 100)
  }
  function up(e: PointerEvent) {
    const from = held.get(e.pointerId)
    held.delete(e.pointerId)
    clearTimeout(from?.timer)
    if (from) endDrag(from.id, e.type === 'pointercancel')
  }
  function key(e: KeyboardEvent, id: string, level: number) {
    const step = { ArrowUp: 5, ArrowRight: 5, ArrowDown: -5, ArrowLeft: -5 }[e.key]
    if (!step) return
    e.preventDefault()
    dragVolume(id, level + step)
    endDrag(id)
  }
</script>

<section style:--n={pc.mixer.length}>
  {#each pc.mixer as fader, i (i)}
    {@render channel(fader, i)}
  {/each}
</section>

{#snippet channel(fader: (typeof pc.mixer)[number], i: number)}
  {#if fader}
    {@const v = pc.volumes[fader.id]}
    {@const level = v?.level ?? 100}
    <div class={['channel', { muted: v?.muted, off: !v?.active }]}>
      <h2><span class="icon"><Icon icon={fader.icon} /></span>{fader.name}</h2>
      <div
        class="slide" role="slider" tabindex="0" aria-label={fader.name} aria-orientation="vertical"
        aria-valuemin="0" aria-valuemax="100" aria-valuenow={level}
        onpointerdown={(e) => v && down(e, fader.id, level)} onpointermove={move}
        onpointerup={up} onpointercancel={up} onkeydown={(e) => v && key(e, fader.id, level)}
      >
        <i style:transform="scaleY({v?.level == null ? 0 : level / 100})"></i>
        <b>{v?.level ?? '–'}</b>
      </div>
      {#if pc.sure?.id === fader.id}<button class="sure" onclick={confirmVolume}>{tr('Confirm')}</button>
      {:else if !fader.id.startsWith('light:')}<button onclick={() => mute(fader.id)}>{fader.id.startsWith('ha:') ? (v?.muted ? tr('Turn on') : tr('Turn off')) : v?.muted ? tr('Unmute') : tr('Mute')}</button>{/if}
    </div>
  {:else}
    <div class="channel off"><h2>{tr('Faders')} {i + 1}</h2><p>{tr('Free. Assign it on the PC.')}</p></div>
  {/if}
{/snippet}

<style>
  section { height: 100%; display: grid; gap: var(--gap); padding: 0 10px 9px; grid-template-columns: repeat(var(--n), minmax(0, 1fr)); }
  .channel { background: var(--s1); border-radius: var(--r); padding: 10px; display: grid; grid-template-rows: auto 1fr 40px; gap: 9px; min-width: 0; }
  h2 { font-size: 14px; font-weight: 600; display: flex; gap: 8px; align-items: center; overflow: hidden; white-space: nowrap; }
  .icon { color: var(--blue); font-size: 17px; }
  .slide { position: relative; background: var(--s2); border-radius: 8px; overflow: hidden; touch-action: none; display: grid; place-items: center; cursor: ns-resize; }
  .slide i { position: absolute; inset: 0; background: var(--blue-d); border-top: 3px solid var(--blue); transform-origin: 0 100%; }
  .slide b { position: relative; font-size: 26px; font-weight: 650; font-variant-numeric: tabular-nums; }
  button { border-radius: 8px; background: var(--s2); }
  button:active { background: var(--s3); }
  p { color: var(--dim); font-size: 12px; line-height: 1.4; }
  .off h2, .off b, .off .icon { color: var(--dim); }
  .muted .slide i { background: var(--s3); border-color: var(--bad); }
  .sure, .muted b, .muted button, .muted .icon { color: var(--bad); }
</style>
