<script lang="ts">
  import { locale, tr } from './tr'
  import { untrack } from 'svelte'
  import { clock } from './clock.svelte'
  import { backdrop } from './backdrop'
  import { connect, media, mute, pc, wake, type Page, type Weather } from './link.svelte'
  import Mixer from './Mixer.svelte'
  import Agenda from './Agenda.svelte'
  import Camera from './Camera.svelte'
  import Home from './Home.svelte'
  import Picker from './Picker.svelte'
  import Wallpapers from './Wallpapers.svelte'
  import Tiles from './Tiles.svelte'
  import Dictation from './Dictation.svelte'
  import { dictation } from './dictate.svelte'
  import Touchpad from './Touchpad.svelte'
  import { pad } from './pad.svelte'
  import { tint } from './tint.svelte'
  import Voice from './Voice.svelte'
  import { closeVoice, voice } from './speech.svelte'

  connect()
  tint(() => pc.tint)

  /** The Mixer isn't a page of the configuration: none can have this name. */
  const MIXER = '\0mixer'
  let current = $state('')
  /** Folder open on the current page. */
  let open = $state<number | null>(null)
  const page = $derived(pc.pages.find((p) => p.name === current))
  const folder = $derived(page?.items.find((x) => x.i === open))
  const visible = $derived(pc.pages.filter((p) => !p.hidden))
  // A hidden page goes last, and only while it's open.
  const tabs = $derived([
    ...visible.map((p) => p.name),
    ...(pc.mixer.length ? [MIXER] : []),
    ...(page?.hidden ? [page.name] : []),
  ])
  const at = $derived(Math.max(0, tabs.indexOf(current)))
  // The Mixer isn't in the configuration: it uses the first page's bar.
  const bar = $derived((page ?? visible[0])?.bar ?? [])

  function show(name: string | undefined) {
    if (!name || (name !== MIXER && !pc.pages.some((p) => p.name === name))) return
    current = name
    open = null
  }
  const go = (i: number) => show(tabs[Math.min(tabs.length - 1, Math.max(0, i))])

  // The automatic page opens when it changes; at the end it goes back only if it's still there.
  let auto: string | null = null
  let back = ''
  function follow(wanted: string | null) {
    if (wanted === auto) return
    if (wanted) {
      if (auto === null || current !== auto) back = current
      show(wanted)
    } else if (current === auto) show(back)
    auto = wanted
  }
  let shift = $state(0)
  let swiping = $state(false)
  let from: number | null = null
  // After a swipe the finger lifts over a button: that click must not count.
  let swallow = false

  // The pages change at every edit in the Studio: stay where you are, even if the page changed
  // name. The first one opens only at the start, or if the open one is gone.
  let before: string[] = []
  $effect(() => {
    const names = pc.pages.map((p) => p.name)
    untrack(() => {
      const old = before
      before = names
      if (!names.length || current === MIXER || names.includes(current)) return
      const renamed = names.length === old.length ? names[old.indexOf(current)] : undefined
      if (renamed && !old.includes(renamed)) {
        if (back === current) back = renamed
        current = renamed
      } else show(names[pc.start])
    })
  })
  $effect(() => {
    const wanted = pc.auto
    untrack(() => follow(wanted))
  })
  $effect(() => {
    const { page } = pc.go
    untrack(() => show(page))
  })

  function down(e: PointerEvent) {
    from = e.clientX
    swallow = false
  }
  function move(e: PointerEvent) {
    if (from === null || tabs.length < 2) return
    const dx = e.clientX - from
    if (!swiping && Math.abs(dx) < 12) return
    swiping = swallow = true
    shift = dx
  }
  function up() {
    if (swiping) {
      const far = innerWidth * 0.14
      const step = shift < -far ? 1 : shift > far ? -1 : 0
      if (step) go(at + step)
    }
    from = null
    shift = 0
    swiping = false
  }
  function click(e: MouseEvent) {
    if (swallow) {
      e.stopPropagation()
      e.preventDefault()
      swallow = false
    }
  }
</script>

<svelte:window oncontextmenu={(e) => e.preventDefault()} onkeydown={(e) => e.key === 'Escape' && (closeVoice(), (pad.open = false), (open = pc.picker = null))} onpointermove={move} onpointerup={up} onpointercancel={up} />

<header>
  <nav>
    {#each tabs as name (name)}
      <button aria-current={name === current ? 'page' : undefined} onclick={() => show(name)}>{name === MIXER ? 'Mixer' : name}</button>
    {/each}
  </nav>
  {#if pc.status === 'connecting'}<span class="link" role="status">{tr('Connecting to the PC…')}</span>{/if}
  {#each bar as item, i (i)}
    {#if item.kind === 'cpu' || item.kind === 'gpu' || item.kind === 'ram'}
      <span class="stat">
        {#if item.label}{item.kind.toUpperCase()}{/if} <b>{pc.stats[item.kind] ?? '–'}%</b>
        <span class="bar"><i style:transform="scaleX({(pc.stats[item.kind] ?? 0) / 100})"></i></span>
      </span>
    {:else if item.kind === 'cpu_temp' || item.kind === 'gpu_temp'}
      <span><i class="fa-solid fa-temperature-half"></i> {#if item.label}{item.kind.slice(0, 3).toUpperCase()}{/if} <b>{(item.kind === 'gpu_temp' ? pc.stats.gpu_temp : pc.sensors.cpu_temp?.[0]) ?? '–'}°</b></span>
    {:else if item.kind === 'media' && pc.media}
      <button class="song" onclick={() => media('toggle')} aria-label={pc.media.playing ? tr('Pause') : tr('Play')}>
        <i class="fa-solid {pc.media.playing ? 'fa-pause' : 'fa-play'}"></i> <span>{pc.media.title}</span>
      </button>
    {:else if item.kind === 'mic'}
      <button onclick={() => mute('mic')} aria-label={tr('Microphone')} aria-pressed={pc.volumes.mic?.muted}>
        <i class="fa-solid {pc.volumes.mic?.muted ? 'fa-microphone-slash' : 'fa-microphone'}"></i>
      </button>
    {:else if item.kind === 'volume'}
      <button onclick={() => mute('master')} aria-label={tr('Master volume')} aria-pressed={pc.volumes.master?.muted}>
        <i class="fa-solid {pc.volumes.master?.muted ? 'fa-volume-xmark' : 'fa-volume-high'}"></i>
        {pc.volumes.master?.level ?? '–'}
      </button>
    {:else if item.kind === 'weather' && pc.weather[item.city || pc.city]}
      {@render sky(item.city || pc.city, pc.weather[item.city || pc.city])}
    {:else if item.kind === 'date'}
      <span>{clock.day.toLocaleDateString(locale, { weekday: 'short', day: 'numeric', month: 'short' })}</span>
    {:else if item.kind === 'clock'}
      <time>{clock.time}{#if item.secs}<small>{clock.secs}</small>{/if}</time>
    {/if}
  {/each}
</header>

{#if pc.status === 'denied'}
  <div class="pair">
    <p>{tr('The PC didn’t give permission.')}</p>
    <button onclick={() => location.reload()}>{tr('Ask again')}</button>
  </div>
{:else if pc.code}
  <div class="pair" role="status">
    <p>{tr('On the PC, open Nexus Studio and press “Allow” next to this code:')}</p>
    <b>{pc.code}</b>
  </div>
{:else}
  <main class={{ stale: pc.status !== 'ready' }} onpointerdown={down} onclickcapture={click}>
    <div class={['track', { swiping }]} style:transform="translateX(calc({-100 * at}% + {shift}px))">
      {#each visible as p (p.name)}{@render tiles(p)}{/each}
      {#if pc.mixer.length}<div class="page" inert={current !== MIXER}><Mixer /></div>{/if}
      {#if page?.hidden}{@render tiles(page)}{/if}
    </div>
  </main>
  {#if pc.panelFor}<Home />{/if}
  {#if voice.open}<Voice />{/if}
  {#if pad.open}<Touchpad />{/if}
  {#if dictation.open}<Dictation />{/if}
  {#if pc.cameraFor}
    <div class="cam" role="dialog" aria-label={tr('Camera')}>
      <Camera entity={pc.cameraFor} full />
      <button onclick={() => (pc.cameraFor = null)}><i class="fa-solid fa-chevron-left"></i> {tr('Back')}</button>
    </div>
  {/if}
  {#if pc.picker?.from === 'groups'}
    <Wallpapers onclose={() => (pc.picker = null)} />
  {:else if pc.picker?.from === 'agenda'}
    <div class="folder" role="dialog" aria-label={tr('Calendar')}>
      <button class="close" onclick={() => (pc.picker = null)}><i class="fa-solid fa-chevron-left"></i> {tr('Calendar')}</button>
      <div class="inside agenda"><Agenda wide /></div>
    </div>
  {:else if pc.picker}
    <Picker source={pc.picker} onclose={() => (pc.picker = null)} />
  {:else if page && folder?.folder}
    <div class="folder" role="dialog" aria-label={folder.name}>
      <button class="close" onclick={() => (open = null)}><i class="fa-solid fa-chevron-left"></i> {folder.name}</button>
      <div class="inside"><Tiles grid={folder.folder} page={page.name} folder={folder.i} /></div>
    </div>
  {/if}
{/if}
{#if pc.status === 'connecting' && !pc.resting && (open !== null || pc.panelFor || pc.picker || pc.cameraFor)}<div class="lost" role="status">{tr('Connecting to the PC…')}</div>{/if}
{#if pc.resting}
  <!-- svelte-ignore a11y_consider_explicit_label -->
  <button class="dark" aria-label={tr('Turn the screens on')} onpointerdown={(e) => { e.preventDefault(); e.stopPropagation() }} onclick={wake}></button>
{/if}
<div class={['toast', { show: pc.toast }]} role="status">{pc.toast}</div>

{#snippet sky(city: string, w: Weather)}
  <span class="sky" aria-label={tr('{0}: {1}, {2} degrees', city, w.text, w.temperature)}><i class={w.icon}></i> {w.temperature}°</span>
{/snippet}

{#snippet tiles(p: Page)}
  <div class="page" style={backdrop(p)} inert={p.name !== current}><Tiles grid={p} page={p.name} onfolder={(x) => (open = x)} /></div>
{/snippet}

<style>
  /* Over what is open: a folder covers the bar that would say it. */
  .lost { position: fixed; z-index: 20; top: 8px; left: 50%; transform: translateX(-50%); padding: 7px 16px; border-radius: 16px; background: var(--s3); color: var(--gold); font-weight: 500; }
  :global(html.tint body) {
    background:
      radial-gradient(90% 110% at 0% 100%, color-mix(in srgb, var(--gold) 26%, transparent), transparent 70%),
      radial-gradient(90% 110% at 100% 0%, color-mix(in srgb, var(--glow) 22%, transparent), transparent 70%), var(--page);
  }
  header { height: var(--bar); display: flex; align-items: center; gap: 14px; padding: 0 14px; }
  nav { display: flex; gap: 4px; flex: 1; min-width: 0; }
  nav button { height: var(--bar); padding: 0 12px; color: var(--dim); font-weight: 500; position: relative; }
  nav button[aria-current] { color: var(--gold); }
  nav button[aria-current]::after {
    content: ''; position: absolute; inset: auto 12px 4px; height: 2px; border-radius: 1px; background: var(--gold);
  }
  time { font-size: 19px; font-weight: 600; font-variant-numeric: tabular-nums; }
  small { font-size: 12px; color: var(--dim); margin-left: 4px; }
  .stat { font-size: 12px; color: var(--dim); font-variant-numeric: tabular-nums; min-width: 58px; }
  .stat b { color: var(--tx); }
  .stat .bar { display: block; height: 3px; margin-top: 3px; border-radius: 2px; background: var(--s3); overflow: hidden; }
  .stat .bar i { display: block; height: 100%; background: var(--blue); transform-origin: 0 0; }
  header > button { height: var(--bar); color: var(--dim); }
  header > button[aria-pressed='true'] { color: var(--bad); }
  .song { display: flex; gap: 8px; align-items: center; max-width: 200px; }
  .song span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .sky i { color: var(--blue); }
  .page { background: center / cover; flex: 0 0 100%; min-width: 0; height: 100%; contain: strict; }
  .folder { position: fixed; inset: 0; background: var(--page); display: flex; flex-direction: column; }
  .close { height: var(--bar); flex: none; align-self: flex-start; padding: 0 20px; color: var(--gold); font-weight: 600; }
  .agenda { padding: 0 20px 14px; }
  .inside { flex: 1; min-height: 0; }
  .link { color: var(--gold); }
  .dark { position: fixed; inset: 0; z-index: 9; background: #000; outline: none; cursor: none; }
  .cam { position: fixed; inset: 0; z-index: 5; background: #000; }
  .cam button { position: absolute; top: 8px; left: 8px; height: 44px; padding: 0 16px; border-radius: 12px; background: color-mix(in srgb, var(--bg) 75%, transparent); color: var(--gold); font-weight: 600; }
  main { height: calc(100% - var(--bar)); overflow: hidden; touch-action: none; }
  .stale { opacity: 0.5; }
  .track { display: flex; height: 100%; will-change: transform; transition: transform 0.22s cubic-bezier(0.2, 0.8, 0.2, 1); }
  .track.swiping { transition: none; }
  .pair { display: grid; place-content: center; justify-items: center; gap: 14px; height: 70%; padding: 0 12%; font-size: 17px; text-align: center; line-height: 1.5; }
  .pair b { font-size: 48px; letter-spacing: 0.12em; line-height: 1; color: var(--gold); font-variant-numeric: tabular-nums; }
  .pair button { height: 44px; padding: 0 20px; border-radius: 8px; background: var(--s2); }
</style>
