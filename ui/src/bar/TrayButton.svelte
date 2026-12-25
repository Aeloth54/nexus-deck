<script lang="ts">
  import { act, bar, type Touch, type TrayIcon } from './host.svelte'

  let { icon, named = false, touched }: { icon: TrayIcon; named?: boolean; touched?(e: MouseEvent, icon: TrayIcon, touch: Touch): void } = $props()
  /** Every button goes to the app. */
  function touch(e: MouseEvent) {
    e.preventDefault()
    const button = (['left', 'middle', 'right'] as const)[e.button]
    if (button) touched?.(e, icon, button === 'left' && e.detail === 2 ? 'twice' : button)
  }
</script>

<button
  class={{ named, upright: bar.edge === 'left' || bar.edge === 'right' }} title={icon.name} aria-label={icon.name}
  onmousedown={(e) => e.preventDefault()} onmouseup={touch}
  onmouseenter={() => act({ t: 'hover', id: icon.id, on: true })} onmouseleave={() => act({ t: 'hover', id: icon.id, on: false })}
  oncontextmenu={(e) => (e.preventDefault(), e.stopPropagation())}
><img src={icon.image} alt="" draggable="false" />{#if named}<span>{icon.name || icon.path.split('\\').at(-1)}</span>{/if}</button>

<style>
  button { flex: none; width: 28px; height: 32px; padding: 0; display: flex; align-items: center; justify-content: center; border-radius: 7px; }
  button:hover { background: var(--s3); }
  .upright { width: 44px; height: 28px; }
  img { flex: none; width: 18px; height: 18px; object-fit: contain; }
  .named { flex: 1; min-width: 0; width: auto; height: 34px; padding: 0 10px; justify-content: start; gap: 10px; text-align: left; }
  .named:hover { background: var(--s2); }
  span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
</style>
