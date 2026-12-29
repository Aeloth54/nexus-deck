<!-- How long each app was used: a week, or one of its days. -->
<script lang="ts">
  import { toast } from '../link.svelte'
  import { locale, tr } from '../tr'
  import { apps, dayOf, long, top, total, week, type Days } from './hours'
  import { openMenu } from './context.svelte'
  import Modal from './Modal.svelte'
  import Reading from './Reading.svelte'
  import { api, attempt } from './store.svelte'

  interface Book { on: boolean; days: Days; names: Record<string, string>; first: string | null }
  let book = $state<Book | null>(null)
  let why = $state('')
  let back = $state(0)
  let day = $state<string | null>(null)
  let asking = $state(false)
  let today = $state(new Date())
  const days = $derived(week(today, back))
  const keys = $derived(days.map(dayOf))
  const before = $derived(week(today, back + 1).map(dayOf))
  const read = async () => {
    const [from, to] = [before[0], keys[6]]
    const now = await api<Book>(`hours?from=${from}&to=${to}`).catch((e: Error) => void (why = e.message))
    if (now && from === before[0]) [book, why] = [now, '']
  }
  $effect(() => {
    void back
    read()
    const timer = setInterval(() => ((today = new Date()), read()), 30_000)
    return () => clearInterval(timer)
  })
  const totals = $derived(keys.map((k) => total(book?.days ?? {}, k)))
  const most = $derived(top(Math.max(...totals)))
  const all = $derived(totals.reduce((a, b) => a + b, 0))
  /** This week is compared with the same days of the one before. */
  const past = $derived.by(() => {
    const now = dayOf(today)
    return before.filter((_, i) => keys[i] <= now).reduce((sum, k) => sum + total(book?.days ?? {}, k), 0)
  })
  const list = $derived(apps(book?.days ?? {}, day ? [day] : keys))
  const some = $derived(!!book?.first)
  const short = (d: Date) => d.toLocaleDateString(locale, { weekday: 'short' })
  const full = (d: Date) => d.toLocaleDateString(locale, { weekday: 'long', day: 'numeric', month: 'long' })
  const date = (d: Date) => d.toLocaleDateString(locale, { day: 'numeric', month: 'short' })

  let icons = $state<Record<string, string | null>>({})
  const asked = new Set<string>()
  $effect(() => {
    for (const [exe] of list.slice(0, 40)) {
      if (asked.has(exe)) continue
      asked.add(exe)
      api<{ icon: string | null }>(`hours/icon?exe=${encodeURIComponent(exe)}`).then((a) => (icons[exe] = a.icon)).catch(() => {})
    }
  })

  async function turn(on: boolean) {
    await attempt(api('hours', 'PUT', { on }))
    read()
  }
  async function clear() {
    asking = false
    if (await attempt(api('hours', 'DELETE'))) toast(tr('Deleted'))
    read()
  }
  /** An app, a day, or an app on a day, about to be deleted. */
  let going = $state<{ exe?: string; day?: string } | null>(null)
  const menu = (e: MouseEvent, exe: string) =>
    openMenu(e, [
      ...(day ? [{ icon: 'fa-solid fa-calendar-xmark', name: tr('Remove it from this day'), bad: true, run: () => (going = { exe, day: day! }) }] : []),
      { icon: 'fa-solid fa-trash', name: tr('Remove this app'), bad: true, run: () => (going = { exe }) },
    ])
  async function forget() {
    const what = new URLSearchParams(going as Record<string, string>)
    going = null
    if (await attempt(api(`hours?${what}`, 'DELETE'))) toast(tr('Deleted'))
    await read()
    if (day && !total(book?.days ?? {}, day)) day = null
  }
  function go(by: number) {
    back = Math.max(0, back + by)
    day = null
  }
</script>

{#if !book}<Reading {why} again={read} />
{:else}
  <article class="rows">
    <label><span><b>{tr('Measure the time at the PC')}</b><small>{tr('Which app is in front and for how long, without titles or sites. It stays in a file of this PC. When nobody touches anything it stops, unless a video or a game is on.')}</small></span><input class="sw" type="checkbox" role="switch" checked={book.on} onchange={(e) => turn(e.currentTarget.checked)} /></label>
  </article>
  {#if some}
    <div class="week">
      <button class="quiet" onclick={() => go(1)} disabled={before[6] < book.first!} aria-label={tr('Week before')}><i class="fa-solid fa-chevron-left"></i></button>
      <b>{back ? `${date(days[0])} – ${date(days[6])}` : tr('This week')}</b>
      <button class="quiet" onclick={() => go(-1)} disabled={!back} aria-label={tr('Week after')}><i class="fa-solid fa-chevron-right"></i></button>
    </div>
    <article class="chart">
      <p class="sum"><strong>{long(all)}</strong>
        {#if past >= 60}<span>{Math.abs(all - past) < 60 ? tr('as much as the same days of the week before') : all > past ? tr('{0} more than the same days of the week before', long(all - past)) : tr('{0} less than the same days of the week before', long(past - all))}</span>{/if}</p>
      <div class="bars">
        <span class="line" style:bottom="100%"><small>{most} h</small></span><span class="line" style:bottom="50%"><small>{most / 2} h</small></span><span class="line" style:bottom="0"></span>
        {#each days as d, i (keys[i])}
          <button aria-pressed={day === keys[i]} class={{ faint: day && day !== keys[i] }} disabled={!totals[i]} onclick={() => (day = day === keys[i] ? null : keys[i])} aria-label="{full(d)}: {long(totals[i])}">
            <i style:height="{(totals[i] / 3600 / most) * 100}%"></i>
            {#if totals[i]}<em style:bottom="{(totals[i] / 3600 / most) * 100}%">{long(totals[i])}</em>{/if}
          </button>
        {/each}
      </div>
      <div class="names" aria-hidden="true">{#each days as d, i (keys[i])}<span class={{ now: keys[i] === dayOf(today) }}>{short(d)}</span>{/each}</div>
    </article>
    <h2>{day ? full(days[keys.indexOf(day)]) : tr('The whole week')}</h2>
    {#if list.length}
      <ol>
        {#each list as [exe, secs] (exe)}
          <li oncontextmenu={(e) => menu(e, exe)}>
            {#if icons[exe]}<img src={icons[exe]} alt="" />{:else}<i class="fa-solid fa-window-maximize"></i>{/if}
            <b title={exe}>{book.names[exe] ?? exe}</b>
            <span class="part"><i style:width="{(secs / list[0][1]) * 100}%"></i></span>
            <span class="long">{long(secs)}</span>
            <button class="quiet" onclick={(e) => menu(e, exe)} aria-label={tr('More about {0}', book.names[exe] ?? exe)}><i class="fa-solid fa-ellipsis"></i></button>
          </li>
        {/each}
      </ol>
    {:else}<p>{tr('Nothing yet: come back in a few minutes.')}</p>{/if}
    {#if day}<button class="bad" onclick={() => (going = { day: day! })}><i class="fa-solid fa-trash"></i> {tr('Delete this day')}</button>{/if}
    <button class="bad" onclick={() => (asking = true)}><i class="fa-solid fa-trash"></i> {tr('Delete everything measured')}</button>
  {:else if book.on}<p>{tr('Nothing yet: come back in a few minutes.')}</p>{/if}
{/if}

{#if going}
  <Modal small title={going.exe ? tr('Remove {0}?', book?.names[going.exe] ?? going.exe) : tr('Delete this day?')} onclose={() => (going = null)}>
    <p>{going.day ? tr('Its time on {0} goes away. It can’t be recovered.', full(days[keys.indexOf(going.day)])) : tr('Its time on every day goes away. It can’t be recovered.')}</p>
    <div class="row"><button class="danger" onclick={forget}>{tr('Delete')}</button><button onclick={() => (going = null)}>{tr('Cancel')}</button></div>
  </Modal>
{/if}
{#if asking}
  <Modal small title={tr('Delete everything measured')} onclose={() => (asking = false)}>
    <p>{tr('The time of every day and app goes away. It can’t be recovered.')}</p>
    <div class="row"><button class="danger" onclick={clear}>{tr('Delete')}</button><button onclick={() => (asking = false)}>{tr('Cancel')}</button></div>
  </Modal>
{/if}

<style>
  ol { background: var(--s1); border-radius: var(--r); }
  .week { display: flex; align-items: center; gap: 8px; margin-top: 8px; }
  .week b { min-width: 130px; text-align: center; }
  .chart { padding: 18px 20px 14px; }
  .sum { display: flex; align-items: baseline; gap: 12px; margin-bottom: 30px; }
  strong { font-size: 26px; font-weight: 650; color: var(--tx); }
  .bars { position: relative; height: 170px; margin-left: 34px; display: grid; grid-template-columns: repeat(7, 1fr); }
  .line { position: absolute; inset: auto 0; height: 1px; background: var(--s3); }
  .line small { position: absolute; right: calc(100% + 8px); top: -9px; font-size: 11px; color: var(--dim); white-space: nowrap; }
  .bars button { position: relative; height: 100%; padding: 0; background: none; border-radius: 4px; }
  .bars button i { position: absolute; inset: auto 0 0; margin: auto; width: 24px; background: var(--blue); border-radius: 4px 4px 0 0; transition: opacity 0.15s; }
  .bars .faint i { opacity: 0.35; }
  .bars button:disabled { opacity: 1; cursor: default; }
  em { position: absolute; inset-inline: 0; margin-bottom: 5px; text-align: center; font-style: normal; font-size: 12px; font-weight: 500; color: var(--dim); opacity: 0; pointer-events: none; }
  .bars button:is(:hover, :focus-visible, [aria-pressed='true']) em { opacity: 1; color: var(--tx); }
  .names { margin: 6px 0 0 34px; display: grid; grid-template-columns: repeat(7, 1fr); text-align: center; font-size: 12px; color: var(--dim); }
  .now { color: var(--gold); font-weight: 600; }
  ol { list-style: none; padding: 0; }
  li { display: grid; grid-template-columns: 24px minmax(120px, 240px) minmax(0, 1fr) 90px 34px; gap: 14px; align-items: center; padding: 6px 12px 6px 18px; }
  li + li { border-top: 1px solid var(--bg); }
  li img { width: 22px; height: 22px; }
  li > i { color: var(--dim); text-align: center; }
  li b { font-weight: 500; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .part { height: 6px; }
  .part i { display: block; height: 100%; min-width: 2px; border-radius: 0 3px 3px 0; background: var(--blue); }
  .long { text-align: right; font-variant-numeric: tabular-nums; }
</style>
