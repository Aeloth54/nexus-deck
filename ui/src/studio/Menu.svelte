<script lang="ts">
  import { menu, type Entry } from './context.svelte'

  let box = $state<HTMLElement>()
  let before: Element | null = null

  $effect(() => {
    if (!box || !menu.items) return
    const here = box
    before = document.activeElement
    // Under an open dialog it would be inert: it must go inside.
    const dialog = [...document.querySelectorAll('dialog[open]')].at(-1)
    if (dialog && !dialog.contains(box)) dialog.append(box)
    box.showPopover()
    const { width, height } = box.getBoundingClientRect()
    box.style.left = `${Math.max(8, Math.min(menu.x, innerWidth - width - 8))}px`
    box.style.top = `${menu.y + height + 8 > innerHeight ? Math.max(8, menu.y - height) : menu.y}px`
    box.focus()
    // Moved into a dialog, Svelte alone wouldn't remove it.
    return () => here.remove()
  })

  function close() {
    menu.items = null
    if (before instanceof HTMLElement && before.isConnected) before.focus({ preventScroll: true })
  }
  function choose(entry: Entry) {
    close()
    entry.run()
  }
  function key(e: KeyboardEvent) {
    if (!menu.items || !box) return
    e.stopPropagation()
    if (e.key === 'Tab') return e.preventDefault()
    const all = [...box.querySelectorAll<HTMLElement>('button:enabled')]
    const at = all.indexOf(document.activeElement as HTMLElement)
    if (e.key === 'Escape') close()
    else if (e.key === 'ArrowDown') all[(at + 1) % all.length]?.focus()
    else if (e.key === 'ArrowUp') all[at <= 0 ? all.length - 1 : at - 1]?.focus()
    else return
    e.preventDefault()
  }
  function away(e: Event) {
    if (menu.items && !box?.contains(e.target as Node)) menu.items = null
  }
</script>

<svelte:window onkeydowncapture={key} onpointerdowncapture={away} onwheelcapture={away} onblur={() => (menu.items = null)} onresize={() => (menu.items = null)} />

{#if menu.items}
  {#key menu.items}
    <div class="menu" popover="manual" role="menu" tabindex="-1" bind:this={box}>
      {#each menu.items as entry, i (i)}
        {#if entry}
          <button role="menuitem" class={{ bad: entry.bad }} disabled={entry.off} onclick={() => choose(entry)}>
            <i class={entry.icon}></i><span>{entry.name}</span>{#if entry.keys}<kbd>{entry.keys}</kbd>{/if}
          </button>
        {:else}<hr />{/if}
      {/each}
    </div>
  {/key}
{/if}

<style>
  .menu {
    position: fixed; inset: auto; margin: 0; min-width: 210px; padding: 5px; border: 1px solid var(--s3); border-radius: var(--r);
    background: var(--sheet); color: var(--tx); box-shadow: 0 10px 30px rgb(0 0 0 / 0.5); outline: none;
  }
  .menu button { width: 100%; height: 32px; padding: 0 10px; display: flex; align-items: center; gap: 10px; border-radius: 6px; background: none; text-align: left; }
  .menu button:hover:enabled, .menu button:focus-visible { background: var(--s2); outline: none; }
  .menu button:disabled { opacity: 0.4; cursor: default; }
  .menu button.bad { color: var(--bad); }
  i { width: 16px; text-align: center; font-size: 12px; color: var(--dim); }
  .bad i { color: inherit; }
  span { flex: 1; }
  kbd { font: inherit; font-size: 12px; color: var(--dim); margin-left: 18px; }
  hr { border: 0; border-top: 1px solid var(--s2); margin: 5px 4px; }
</style>
