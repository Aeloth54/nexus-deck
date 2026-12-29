<script module lang="ts">
  /** In the menu of the right click. `stays`: it opens another menu. `sure`: what it asks at the first
   * touch. `write`: what it starts from, for those that want a text. */
  export interface Item { icon?: string; name: string; bad?: boolean; stays?: boolean; line?: boolean; off?: boolean; on?: boolean; keys?: string; items?: Item[]; sure?: string; write?: string; run?(text?: string): void }
  export const divider: Item = { name: '', line: true }
</script>

<!-- A menu of the bar, with what is inside its items. -->
<script lang="ts">
  import { tr } from '../tr'

  let { items, reading = false, close }: { items: Item[]; /** More of them are on their way. */ reading?: boolean; close(): void } = $props()
  /** The part that is open. */
  let open = $state('')
  /** Touched once: it asks, or waits for a text. */
  let sure = $state('')
  let text = $state('')
  let box = $state<HTMLElement>()

  $effect(() => {
    const before = document.activeElement as HTMLElement | null
    box?.focus()
    return () => before?.isConnected && before.focus()
  })
  function touch(item: Item, key: string, above: string) {
    if (item.items) return void (open = open === key || open.startsWith(`${key}.`) ? above : key)
    if (item.write !== undefined && sure !== key) return void ((text = item.write), (sure = key))
    if (item.sure && sure !== key) return void (sure = key)
    if (!item.stays) close()
    item.run?.()
  }
  function done(e: SubmitEvent, item: Item) {
    e.preventDefault()
    close()
    if (text.trim() && text !== item.write) item.run?.(text.trim())
  }
  function keys(e: KeyboardEvent) {
    if ((e.target as HTMLElement).tagName === 'INPUT') return void (e.key !== 'Escape' && e.stopPropagation())
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!step || !box) return
    e.preventDefault()
    e.stopPropagation()
    const all = [...box.querySelectorAll<HTMLElement>('button:enabled')]
    const now = all.indexOf(document.activeElement as HTMLElement)
    all.at(now < 0 && step < 0 ? -1 : (now + step) % all.length)?.focus()
  }
  /** A name without its ending, that rarely changes. */
  const choose = (el: HTMLInputElement) => {
    el.focus()
    const end = el.value.lastIndexOf('.')
    el.setSelectionRange(0, end > 0 ? end : el.value.length)
  }
</script>

{#snippet list(items: Item[], above: string)}
  {const ticks = $derived(items.some((i) => i.on))}
  {#each items as item, i (i)}
    {const key = $derived(above ? `${above}.${i}` : `${i}`)}
    {const wide = $derived(open === key || open.startsWith(`${key}.`))}
    {#if item.line}<hr />
    {:else if item.write !== undefined && sure === key}
      <form onsubmit={(e) => done(e, item)}><input bind:value={text} aria-label={item.name} maxlength="200" autocomplete="off" spellcheck="false" {@attach (e) => choose(e as HTMLInputElement)} /></form>
    {:else}
      <button class={{ bad: item.bad || sure === key }} disabled={item.off} aria-expanded={item.items ? wide : undefined} onclick={() => touch(item, key, above)}>
        {#if item.icon}<i class="fa-solid {item.icon}"></i>{:else if ticks || !above}<i class={['fa-solid', { 'fa-check': item.on }]}></i>{/if}
        <span>{sure === key && item.sure ? item.sure : item.name}</span>
        {#if item.keys}<small>{item.keys}</small>{/if}
        {#if item.items}<i class={['fa-solid', 'fa-chevron-down', 'more', { wide }]}></i>{/if}
      </button>
      {#if wide && item.items && !item.off}<div class="inside">{@render list(item.items, key)}</div>{/if}
    {/if}
  {/each}
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div bind:this={box} role="group" aria-label={tr('Menu')} tabindex="-1" onkeydown={keys}>
  {@render list(items, '')}
  {#if reading}<p><i class="fa-solid fa-spinner fa-spin"></i>{tr('More from Windows…')}</p>{/if}
</div>

<style>
  div:focus { outline: none; }
  hr { height: 1px; margin: 5px 10px; border: none; background: var(--s3); }
  button, p { width: 100%; min-height: 32px; padding: 6px 10px; display: flex; align-items: center; gap: 10px; border-radius: 7px; text-align: left; }
  button:hover:enabled, button:focus-visible { background: var(--s3); }
  button:disabled { color: var(--dim); opacity: 0.6; cursor: default; }
  p { color: var(--dim); }
  span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  small { flex: none; color: var(--dim); }
  i { flex: none; width: 16px; text-align: center; color: var(--dim); font-size: 13px; }
  .bad, .bad i { color: var(--bad); }
  .more { font-size: 11px; transition: transform 0.12s; }
  .wide { transform: rotate(180deg); }
  .inside { margin-left: 18px; padding-left: 4px; border-left: 1px solid var(--s3); }
  form { padding: 2px 4px; }
  input { width: 100%; height: 32px; padding: 0 9px; border-radius: 7px; border: 1px solid var(--blue); background: var(--s1); color: var(--tx); font: inherit; outline: none; }
</style>
