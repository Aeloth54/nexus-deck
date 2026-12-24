<script lang="ts">
  import { tr } from '../tr'
  import Entity from './Entity.svelte'
  import { commandName, fieldName, natural, unitName, type Command, type Field, type HomeEntity } from './home.svelte'
  import { api, commit } from './store.svelte'

  let { target, value, onpick }: { target: any; value: string; onpick: (e: HomeEntity) => void } = $props()
  const id = $props.id()
  let list = $state<Command[] | null>(null)
  let why = $state('')
  let manual = $state(false)
  $effect(() => {
    const entity = value
    list = null
    why = ''
    if (!entity) return
    api<Command[]>(`entities/${encodeURIComponent(entity)}/commands`).then(
      (l) => { if (entity === value) list = l },
      (e) => { if (entity === value) why = e.message },
    )
  })
  const usual = $derived(natural(value))
  // The command equal to the normal tap is only useful if it accepts extra values.
  const shown = $derived(
    (list ?? []).flatMap((c) => {
      const name = commandName(c, value)
      if (name !== usual) return [{ service: c.service, name }]
      return c.fields.length || c.service === target.service ? [{ service: c.service, name: tr('{0}, with values', name) }] : []
    }),
  )
  const service = $derived<string>(target.service ?? '')
  const command = $derived(list?.find((c) => c.service === service))
  // A command the list doesn't know is shown and changed by hand.
  const byHand = $derived(manual || (!!service && !!(list || why) && !command))
  const main = $derived(command?.fields.filter((f) => !f.extra || f.required) ?? [])
  const more = $derived(command?.fields.filter((f) => f.extra && !f.required) ?? [])

  function choose(next: string) {
    manual = next === '?'
    if (!manual) {
      target.service = next || undefined
      target.data = undefined
      commit()
    }
  }
  function put(key: string, v: unknown) {
    const data = { ...target.data }
    if (v === '' || v === undefined || Number.isNaN(v)) delete data[key]
    else data[key] = v
    target.data = Object.keys(data).length ? data : undefined
    commit()
  }
  const hex = (c: unknown) => (Array.isArray(c) ? '#' + c.slice(0, 3).map((n) => Number(n).toString(16).padStart(2, '0')).join('') : '#ffffff')
  const rgb = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16))
  function loose(text: string) {
    try { return JSON.parse(text) } catch { return text }
  }
  const range = (f: Field) => [f.min !== null && f.max !== null ? tr('from {0} to {1}', f.min, f.max) : '', unitName(f.unit)].filter(Boolean).join(' ')
  let bad = $state(false)
  function setData(text: string) {
    try {
      target.data = text.trim() ? JSON.parse(text) : undefined
      bad = false
      commit()
    } catch {
      bad = true
    }
  }
</script>

{#snippet field(f: Field)}
  <label for="{id}{f.key}" title={f.description}>{fieldName(f)}{f.required ? '' : tr(' (optional)')}</label>
  {#if f.kind === 'select'}
    <select id="{id}{f.key}" value={target.data?.[f.key] ?? ''} onchange={(e) => put(f.key, e.currentTarget.value)}>
      <option value="">{f.required ? tr('Choose…') : tr('As it is now')}</option>
      {#each f.options as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
      {#if target.data?.[f.key] !== undefined && !f.options.some((o) => o.value === target.data[f.key])}<option value={target.data[f.key]}>{target.data[f.key]}</option>{/if}
    </select>
  {:else if f.kind === 'bool'}
    <select id="{id}{f.key}" value={String(target.data?.[f.key] ?? '')} onchange={(e) => put(f.key, e.currentTarget.value === '' ? '' : e.currentTarget.value === 'true')}>
      <option value="">{f.required ? tr('Choose…') : tr('As it is now')}</option><option value="true">{tr('Yes')}</option><option value="false">No</option>
    </select>
  {:else if f.kind === 'number'}
    <input id="{id}{f.key}" type="number" min={f.min} max={f.max} step={f.step ?? 'any'} placeholder={range(f)} value={target.data?.[f.key] ?? ''} onchange={(e) => put(f.key, e.currentTarget.valueAsNumber)} />
  {:else if f.kind === 'color'}
    <div class="row">
      <input id="{id}{f.key}" class="grow" type="color" value={hex(target.data?.[f.key])} onchange={(e) => put(f.key, rgb(e.currentTarget.value))} />
      {#if target.data?.[f.key]}<button class="quiet" onclick={() => put(f.key, '')}>{tr('Remove')}</button>{:else}<span>{tr('As it is now')}</span>{/if}
    </div>
  {:else if f.kind === 'json'}
    <input id="{id}{f.key}" value={target.data?.[f.key] === undefined ? '' : JSON.stringify(target.data[f.key])} onchange={(e) => put(f.key, loose(e.currentTarget.value.trim()))} />
  {:else}
    <input id="{id}{f.key}" type={f.kind} value={target.data?.[f.key] ?? ''} onchange={(e) => put(f.key, e.currentTarget.value)} />
  {/if}
{/snippet}

<Entity {value} {onpick} />

{#if value}
  <label for="{id}c">{tr('Command')}</label>
  <select id="{id}c" value={byHand ? '?' : service} onchange={(e) => choose(e.currentTarget.value)}>
    <option value="">{usual ?? tr('Choose…')}</option>
    {#each shown as c (c.service)}<option value={c.service}>{c.name}</option>{/each}
    {#if service && !command && !byHand}<option value={service}>{service}</option>{/if}
    <option value="?">{tr('Written by hand…')}</option>
  </select>
  {#if why}<p>{why}</p>
  {:else if list && !list.length && !usual}<p>{tr('This item is read-only: the button shows its state.')}</p>{/if}

  {#if byHand}
    <label for="{id}s">{tr('Service')}</label>
    <input id="{id}s" value={service} placeholder="light.turn_on" oninput={(e) => { manual = true; target.service = e.currentTarget.value.trim() || undefined; commit() }} />
    <label for="{id}d">{tr('Data (JSON)')}</label>
    <input id="{id}d" value={target.data ? JSON.stringify(target.data) : ''} placeholder={'{"brightness_pct": 30}'} aria-invalid={bad} onchange={(e) => setData(e.currentTarget.value)} />
    {#if bad}<p class="bad">{tr('Not valid JSON.')}</p>{/if}
  {:else if command}
    {#each main as f (f.key)}{@render field(f)}{/each}
    {#if main.some((f) => !f.required)}<p>{tr('Empty values stay as they are.')}</p>{/if}
    {#if more.length}
      <details open={more.some((f) => target.data?.[f.key] !== undefined)}>
        <summary>{tr('More options')}</summary>
        {#each more as f (f.key)}{@render field(f)}{/each}
      </details>
    {/if}
  {/if}
{/if}

<style>
  details { display: grid; gap: 6px; }
  summary { color: var(--dim); cursor: pointer; padding: 4px 0; }
  .bad { color: var(--bad); }
</style>
