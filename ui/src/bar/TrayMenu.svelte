<!-- The menu of an app with an icon next to the clock, as Nexus shows it. -->
<script lang="ts">
  import { tr } from '../tr'
  import type { MenuItem, TrayIcon } from './host.svelte'

  let { icon, items, choose }: { icon: TrayIcon; items: MenuItem[]; choose(path: [number, string][]): void } = $props()
  /** The part that is open. */
  let open = $state('')
  let box = $state<HTMLElement>()
  const some = $derived(items.some((i) => i.on))
  function keys(e: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!step || !box) return
    e.preventDefault()
    const all = [...box.querySelectorAll<HTMLElement>('button:enabled')]
    const now = all.indexOf(document.activeElement as HTMLElement)
    all.at(now < 0 && step < 0 ? -1 : (now + step) % all.length)?.focus()
  }
</script>

<svelte:window onkeydown={keys} />

{#snippet list(items: MenuItem[], above: [number, string][], ticks: boolean)}
  {#each items as item, i (i)}
    {const path = $derived<[number, string][]>([...above, [i, item.name]])}
    {const key = $derived(path.map(([at]) => at).join('.'))}
    {const wide = $derived(open === key || open.startsWith(`${key}.`))}
    {#if item.line}<hr />
    {:else}
      <button class={{ main: item.main }} disabled={item.off} aria-expanded={item.items.length ? wide : undefined} onclick={() => (item.items.length ? (open = wide ? above.map(([at]) => at).join('.') : key) : choose(path))}>
        {#if ticks}<i class={['fa-solid', { 'fa-check': item.on }]}></i>{/if}
        <span>{item.name}</span>
        {#if item.keys}<small>{item.keys}</small>{/if}
        {#if item.items.length}<i class={['fa-solid', 'fa-chevron-down', 'more', { wide }]}></i>{/if}
      </button>
      {#if wide && !item.off}<div class="inside">{@render list(item.items, path, item.items.some((one) => one.on))}</div>{/if}
    {/if}
  {/each}
{/snippet}

<div bind:this={box} role="group" aria-label={tr('Menu of {0}', icon.name)}>
  <header><img src={icon.image} alt="" /><b>{icon.name.split('\n')[0] || icon.path.split('\\').at(-1)}</b></header>
  {@render list(items, [], some)}
</div>

<style>
  header { display: flex; align-items: center; gap: 10px; padding: 6px 10px 8px; color: var(--dim); font-size: 12px; }
  header img { flex: none; width: 16px; height: 16px; object-fit: contain; }
  header b { font-weight: 600; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  hr { height: 1px; margin: 5px 10px; border: none; background: var(--s3); }
  button { width: 100%; min-height: 32px; padding: 6px 10px; display: flex; align-items: center; gap: 10px; border-radius: 7px; text-align: left; }
  button:hover:enabled, button:focus-visible { background: var(--s3); }
  button:disabled { color: var(--dim); opacity: 0.6; cursor: default; }
  span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .main span { font-weight: 600; }
  small { flex: none; color: var(--dim); }
  i { flex: none; width: 14px; text-align: center; color: var(--blue); font-size: 12px; }
  .more { color: var(--dim); transition: transform 0.12s; }
  .wide { transform: rotate(180deg); }
  .inside { margin-left: 16px; padding-left: 4px; border-left: 1px solid var(--s3); }
</style>
