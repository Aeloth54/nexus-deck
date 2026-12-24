<script module lang="ts">
  // The names are read from Font Awesome's style sheet, so the list is always the right one.
  let names: Promise<string[]> | undefined
  async function read() {
    const css = await (await fetch('/vendor/fontawesome/css/fontawesome.min.css')).text()
    const found = new Set<string>()
    for (const [, selectors] of css.matchAll(/([^{}]+)\{--fa:/g))
      // Of several names for the same icon one is enough.
      for (const s of selectors.split(',').slice(0, 1)) {
        const name = s.trim().match(/^\.fa-([a-z0-9-]+)$/)?.[1]
        if (name) found.add(name)
      }
    // Letters, digits and signs last: people usually look for a drawing.
    const sign = (n: string) => n.length < 2 || css.includes(`.fa-${n}{--fa:"\\`) === false
    return [...found].sort((a, b) => +sign(a) - +sign(b))
  }
</script>

<script lang="ts">
  import { tr } from '../tr'
  import Icon from '../Icon.svelte'
  import { brands } from './brands'
  import { words } from './catalog'
  import Modal from './Modal.svelte'
  import { api, attempt } from './store.svelte'

  let { value, onpick, onclose }: { value: string; onpick: (icon: string) => void; onclose: () => void } = $props()
  let query = $state('')
  let all = $state<string[]>([])
  let own = $state<string[]>([])
  names ??= read()
  names.then((n) => (all = n))
  attempt(api<string[]>('icons')).then((i) => (own = i ?? []))

  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase()
    if (!q) return all.slice(0, 240)
    const terms = q.split(/\s+/).map((t) => [t, ...(words[t]?.split(' ') ?? [])])
    return all.filter((n) => terms.every((t) => t.some((w) => n.includes(w)))).slice(0, 240)
  })
  const full = (n: string) => `${brands.has(n) ? 'fa-brands' : 'fa-solid'} fa-${n}`
  function pick(icon: string) {
    onpick(icon)
    onclose()
  }
  async function file() {
    const answer = await attempt(api<{ path: string | null }>('choose/icon', 'POST'))
    if (answer?.path) pick(answer.path)
  }
</script>

<Modal title={tr('Choose an icon')} {onclose}>
  <div class="row">
    <input class="grow" type="search" placeholder={tr('Search, for example light or game')} bind:value={query} aria-label={tr('Search an icon')} />
    <button onclick={file}>{tr('From the PC…')}</button>
  </div>
  <div class="icons">
    {#if !query}
      {#each own as icon (icon)}<button class={{ on: icon === value }} onclick={() => pick(icon)} aria-label={icon.split('/').at(-1)}><Icon {icon} /></button>{/each}
    {/if}
    {#each shown as n (n)}
      <button class={{ on: full(n) === value }} onclick={() => pick(full(n))} title={n} aria-label={n}><i class={full(n)}></i></button>
    {:else}
      <p>{tr('No icon with this name.')}</p>
    {/each}
  </div>
</Modal>

<style>
  .icons { overflow-y: auto; display: grid; grid-template-columns: repeat(auto-fill, minmax(48px, 1fr)); gap: 6px; align-content: start; }
  .icons button { height: 48px; padding: 0; font-size: 20px; display: grid; place-items: center; }
  .icons .on { outline: 2px solid var(--gold); }
  .icons p { grid-column: 1 / -1; }
</style>
