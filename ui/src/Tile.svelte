<script lang="ts">
  import { tr } from './tr'
  import Camera from './Camera.svelte'
  import Calendar from './Calendar.svelte'
  import { coming } from './agenda'
  import { clock } from './clock.svelte'
  import Events from './Events.svelte'
  import Game from './Game.svelte'
  import Hours from './Hours.svelte'
  import Icon from './Icon.svelte'
  import Meter from './Meter.svelte'
  import Player from './Player.svelte'
  import Printer from './Printer.svelte'
  import { mute, openPanel, pc, press, tapId, type Item } from './link.svelte'
  import Timer from './Timer.svelte'
  import Volume from './Volume.svelte'
  import { dictate, lift } from './dictate.svelte'
  import { pad } from './pad.svelte'
  import { openVoice } from './speech.svelte'
  import Weather from './Weather.svelte'
  import Words from './Words.svelte'

  let { item, page, folder, onfolder }: {
    item: Item
    page: string
    folder?: number
    onfolder?: (i: number) => void
  } = $props()

  // The pressed button: on the page or inside the folder.
  const at = $derived<[number, number?]>(folder === undefined ? [item.i] : [folder, item.i])
  const tap = () => press(page, ...at)
  const asking = $derived(pc.confirm === tapId(page, ...at))

  // Long press: the click that comes when the finger lifts doesn't count.
  let timer = 0
  let held = false
  let start = { x: 0, y: 0 }
  function down(e: PointerEvent) {
    held = false
    clearTimeout(timer)
    const walls = item.kind === 'wallpaper'
    // An item of the home opens its controls, unless something else was chosen.
    const panel = !item.hold && item.entity && pc.home[item.entity]?.panel ? item.entity : null
    // The heart and the Music widget let you choose what to listen to.
    const music = !item.hold && pc.spotify && (item.kind === 'media' || item.shows === 'like')
    if (!item.hold && !walls && !panel && !music) return
    start = { x: e.clientX, y: e.clientY }
    timer = window.setTimeout(() => {
      held = true
      navigator.vibrate?.(30)
      if (walls) pc.picker = desktop ? { from: 'groups' } : { from: 'walls', wall: Number(item.target) }
      else if (panel) openPanel(panel)
      else if (music) pc.picker = { from: 'spotify', tab: 'tracks' }
      else press(page, at[0], at[1], true)
    }, 600)
  }
  const release = () => clearTimeout(timer)
  function move(e: PointerEvent) {
    if (Math.hypot(e.clientX - start.x, e.clientY - start.y) > 12) release()
  }
  /** After a long press the finger lifts over a player button: it must not press it. */
  function swallow(e: MouseEvent) {
    if (held) e.stopPropagation()
    held = false
  }
  function click() {
    if (held) held = false
    else if (item.mutes) mute(item.mutes)
    else if (camera) pc.cameraFor = item.entity!
    else tap()
  }

  const camera = $derived(item.camera && !!pc.home[item.entity ?? '']?.live)

  const radio = $derived(item.shows === 'wifi' || item.shows === 'bluetooth' ? pc.radios[item.shows] : undefined)

  /** Icon, label and look of the button right now. */
  const face = $derived.by(() => {
    const plain = { icon: item.icon, name: item.name, on: false, bad: false, idle: false, badge: '', state: '', color: '' }
    if (asking) return { ...plain, name: tr('Tap again'), bad: true }
    if (item.alt && pc.alts.includes(item.alt))
      return { ...plain, icon: item.altIcon ?? item.icon, name: item.altName ?? item.name, on: true }
    if (item.mutes) {
      const name = item.mutes === 'mic' ? tr('Microphone') : 'Audio'
      if (!muted) return { ...plain, name }
      const icon = item.icon.endsWith('fa-microphone') ? 'fa-solid fa-microphone-slash' : item.icon
      return { ...plain, icon: item.onIcon ?? icon, name: item.onName ?? tr('Muted'), bad: true }
    }
    if (item.shows === 'bin') {
      const n = pc.bin ?? 0
      if (!n) return { ...plain, idle: pc.bin === 0 }
      return { ...plain, icon: item.onIcon ?? item.icon, name: item.onName ?? item.name, badge: n > 99 ? '99+' : `${n}` }
    }
    if (radio !== undefined) return radio ? { ...plain, icon: item.onIcon ?? item.icon, name: item.onName ?? item.name, on: true, color: item.onColor ?? '' } : { ...plain, idle: radio === null }
    if (item.shows === 'close') return pc.game ? { ...plain, name: tr('Close {0}', pc.game.title) } : { ...plain, idle: true }
    if (item.shows === 'like') {
      if (pc.liked) return { ...plain, icon: item.onIcon ?? item.icon, name: item.onName ?? item.name, color: item.onColor ?? '' }
      const empty = item.icon.replace(/^fa-solid fa-heart$/, 'fa-regular fa-heart').replace(/^mdi:heart$/, 'mdi:heart-outline')
      return { ...plain, icon: empty, idle: pc.liked === null }
    }
    if (item.shows === 'play' && pc.media?.playing)
      return { ...plain, icon: item.onIcon ?? item.icon.replace(/fa-play$/, 'fa-pause'), name: item.onName ?? item.name }
    if (item.entity && pc.home[item.entity]) {
      const e = pc.home[item.entity]
      if (!e.ok) return { ...plain, idle: true, state: e.text }
      return { ...plain, icon: e.on ? (item.onIcon ?? item.icon) : item.icon, name: e.on ? (item.onName ?? item.name) : item.name, on: e.on && !item.silent, state: item.quiet || item.silent ? '' : e.text, color: e.on ? (e.color ? `rgb(${e.color.join(' ')})` : (item.onColor ?? '')) : '' }
    }
    if (item.obs && pc.obs.includes(item.obs))
      return { ...plain, icon: item.onIcon ?? item.icon, name: item.onName ?? item.name, on: true }
    if (item.scene && pc.scenes.run.id === item.scene)
      return { ...plain, icon: item.onIcon ?? item.icon, name: item.onName ?? item.name, on: true }
    if (item.app && pc.running.includes(item.app))
      return { ...plain, icon: item.onIcon ?? item.icon, name: item.onName ?? item.name, on: true }
    return plain
  })

  const soon = $derived(item.kind === 'calendar' ? coming(pc.events, clock.now).slice(0, 8) : [])

  const stats: Record<string, [string, string, string]> = {
    cpu: ['CPU', 'fa-solid fa-microchip', '%'],
    gpu: ['GPU', 'fa-solid fa-display', '%'],
    ram: ['RAM', 'fa-solid fa-memory', '%'],
    gpu_temp: [tr('GPU temp.'), 'fa-solid fa-temperature-half', '°'],
  }
  const stat = $derived(item.kind === 'sys_stat' ? stats[item.target ?? 'cpu'] : undefined)
  const units = { Temperature: '°', Fan: tr(' rpm'), Control: '%' }
  const sensor = $derived(item.kind === 'sys_stat' && !stat ? { now: pc.sensors[item.target ?? ''] } : undefined)
  const now = $derived(sensor?.now)
  const batteries = $derived(pc.batteries.filter((b) => !item.hide?.includes(b.id)))
  const desktop = $derived(pc.desktop?.set ? pc.desktop : null)
  const wall = $derived(pc.walls[item.target ?? ''])
  let speaking = $state(false)
  function quiet() {
    if (speaking) lift()
    speaking = false
  }
  let rolled = $state(0)
  const roll = () => (rolled = 1 + Math.floor(Math.random() * (Number(item.target) || 6)))
  const muted = $derived(item.mutes ? (pc.volumes[item.mutes]?.muted ?? false) : false)
  /** A color that doesn't come from the theme. */
  const own = (color?: string | null) => (color ? `color-mix(in oklab, ${color} var(--keep), #000)` : undefined)
</script>

<div
  class="tile"
  style:grid-area="{item.y + 1} / {item.x + 1} / span {item.h} / span {item.w}"
  style:--w={item.w}
  style:--h={item.h}
  style:--scale={item.scale}
  style:--c={own(item.color)}
>
  {#if camera}
    <button
      class="wall" onclick={click} onpointerdown={down} onpointermove={move} onpointerup={release} onpointercancel={release}
      oncontextmenu={(e) => e.preventDefault()} aria-label={tr('{0}. Tap to enlarge it', item.name)}
    >
      <Camera entity={item.entity!} />
      {#if item.label}<span>{item.name}</span>{/if}
    </button>
  {:else if item.mutes || item.kind === 'button'}
    <button
      class={['key', { on: face.on, bad: face.bad, idle: face.idle }]}
      onclick={click}
      onpointerdown={down}
      onpointermove={move}
      onpointerup={release}
      onpointercancel={release}
      oncontextmenu={(e) => e.preventDefault()}
      aria-pressed={item.mutes ? muted : item.shows === 'like' ? !!pc.liked : (radio ?? undefined)}
      aria-label={face.name || item.name}
    >
      <span class="icon" style:--c={own(face.color)}><Icon icon={face.icon} /></span>
      {#if item.label || asking}<span class="label">{face.name}</span>{/if}
      {#if face.state && !asking}<span class="label state">{face.state}</span>{/if}
      {#if face.badge}<b class="badge">{face.badge}</b>{/if}
    </button>
  {:else if item.kind === 'audio_output'}
    <button class="key" onclick={tap} aria-label={tr('Audio output: {0}. Tap to change it', pc.output ?? tr('none'))}>
      <span class="icon"><Icon icon={item.icon} /></span>
      {#if item.label}<span class="label">{pc.output ?? tr('No output')}</span>{/if}
    </button>
  {:else if item.kind === 'ask'}
    <button class="key" onclick={() => openVoice(item.target)} aria-label={item.name || tr('Ask the AI')}>
      <span class="icon"><Icon icon={item.icon} /></span>
      {#if item.label}<span class="label">{item.name}</span>{/if}
    </button>
  {:else if item.kind === 'touchpad'}
    <button class="key" onclick={() => (pad.open = true)} aria-label={item.name || 'Touchpad'}>
      <span class="icon"><Icon icon={item.icon} /></span>
      {#if item.label}<span class="label">{item.name}</span>{/if}
    </button>
  {:else if item.kind === 'dictate'}
    <!-- The finger may move while speaking: the page must not. -->
    <button
      class={['key', 'talk', { on: speaking }]}
      onpointerdown={(e) => { e.stopPropagation(); e.currentTarget.setPointerCapture(e.pointerId); speaking = true; dictate(item.target, item.byPhone) }}
      onpointerup={quiet} onpointercancel={quiet} onlostpointercapture={quiet}
      oncontextmenu={(e) => e.preventDefault()} aria-label={tr('{0}. Hold it while you speak', item.name || tr('Dictate'))}
    >
      <span class="icon"><Icon icon={item.icon} /></span>
      {#if item.label}<span class="label">{item.name}</span>{/if}
    </button>
  {:else if item.kind === 'category_volume'}
    <Volume {item} />
  {:else if item.kind === 'calendar'}
    <button class="pad" onclick={() => (pc.picker = { from: 'agenda' })} aria-label={tr('Calendar')}>
      <div class="month"><Calendar /></div>
      {#if soon.length}<div class="soon-list"><Events events={soon} /></div>{/if}
    </button>
  {:else if item.kind === 'folder'}
    <button class="key" onclick={() => onfolder?.(item.i)} aria-label={tr('Folder {0}', item.name)}>
      <span class="icon"><Icon icon={item.icon} /></span>
      {#if item.label}<span class="label">{item.name}</span>{/if}
    </button>
  {:else if item.kind === 'game_session'}
    <Game />
  {:else if item.kind === 'media'}
    <div
      class="hold" role="group" aria-label={tr('Music{0}', pc.spotify ? tr('. Hold to choose what to listen to') : '')}
      onpointerdown={down} onpointermove={move} onpointerup={release} onpointercancel={release}
      onclickcapture={swallow} oncontextmenu={(e) => e.preventDefault()}
    >
      <Player />
    </div>
  {:else if item.kind === 'hours'}
    <Hours />
  {:else if item.kind === 'lyrics'}
    <div class="lyrics" style:--sung={own(pc.media?.accent)}><Words /></div>
  {:else if item.kind === 'battery'}
    <div class="list">
      {#each batteries as b (b.id)}
        <Meter icon={b.icon} name={b.name} value={b.level} charging={b.charging} />
      {:else}
        <span class="label">{tr('No device is on')}</span>
      {/each}
    </div>
  {:else if stat}
    <div class="list"><Meter icon={stat[1]} name={stat[0]} unit={stat[2]} value={pc.stats[item.target as 'cpu'] ?? null} /></div>
  {:else if sensor}
    <div class="list"><Meter icon={item.icon} name={item.name} unit={now ? units[now[1]] : ''} value={now?.[0] ?? null} part={now?.[1] === 'Fan' ? null : (now?.[0] ?? 0) / 100} /></div>
  {:else if item.kind === 'dice'}
    <button class="key" onclick={roll} aria-label={tr('Roll {0}', item.name)}>
      <span class="icon"><Icon icon={item.icon} /></span>
      <span class="label roll" aria-live="polite">{rolled || item.name}</span>
    </button>
  {:else if item.kind === 'weather'}
    <Weather city={item.target || pc.city} />
  {:else if item.kind === 'printer'}
    <Printer {item} />
  {:else if item.kind === 'timer' || item.kind === 'stopwatch'}
    <Timer {item} id={tapId(page, ...at)} />
  {:else if item.kind === 'wallpaper' && desktop}
    <button
      class="wall desktop" onclick={click} onpointerdown={down} onpointermove={move} onpointerup={release} onpointercancel={release}
      oncontextmenu={(e) => e.preventDefault()}
      aria-label={tr('Wallpapers {0}. Tap for the next ones, hold to choose', desktop.set)}
    >
      <!-- In millimeters, as on the desk; every tile crops its own piece. -->
      <svg viewBox="0 0 {desktop.w} {desktop.h}" aria-hidden="true">
        {#each desktop.screens as s, n (n)}
          <svg x={s.x + 5} y={s.y + 5} width={s.w - 10} height={s.h - 10}>
            <rect width="100%" height="100%" />
            {#if s.image}
              <image
                href="/image/{s.image}" preserveAspectRatio="xMidYMid slice"
                x={s.span ? -s.x - 5 : 0} y={s.span ? -s.y - 5 : 0} width={s.span ? desktop.w : s.w - 10} height={s.span ? desktop.h : s.h - 10}
              />
            {/if}
          </svg>
        {/each}
      </svg>
      <span>{desktop.set}</span>
    </button>
  {:else if item.kind === 'wallpaper' && wall}
    <button
      class="wall" onclick={click} onpointerdown={down} onpointermove={move} onpointerup={release} onpointercancel={release}
      oncontextmenu={(e) => e.preventDefault()}
      aria-label={tr('Wallpaper {0} of {1}. Tap for the next one, hold to choose', wall.index, wall.total)}
    >
      {#if wall.image}<img src="/image/{wall.image}" alt="" draggable="false" />{/if}
      <span>{wall.total ? `${wall.index || '–'} / ${wall.total}` : tr('Empty folder')}</span>
    </button>
  {:else}
    <div class="key soon">
      <span class="icon"><Icon icon={item.icon} /></span>
      <span class="label">{tr('Coming soon')}</span>
    </div>
  {/if}
</div>

<style>
  .lyrics { height: 100%; padding: 4px 14px; font-size: 17px; font-weight: 600; text-align: center; }
  .tile { background: var(--s1); border-radius: var(--r); overflow: hidden; min-width: 0; min-height: 0; contain: strict; }
  .hold { height: 100%; }
  .tile:has(> .key:active, > .wall:active) { transform: scale(0.95); }
  .key {
    width: 100%; height: 100%; display: flex; flex-direction: column; align-items: center;
    justify-content: center; gap: 4px;
  }
  .icon {
    color: var(--c, var(--blue));
    font-size: calc(min(var(--w) * var(--vw, 100vw) / var(--cols), var(--h) * (var(--vh, 100vh) - var(--bar)) / var(--rows)) * 0.3 * var(--scale));
  }
  .label { font-size: 11px; color: var(--dim); max-width: 94%; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .talk { touch-action: none; }
  .state { color: var(--tx); margin-top: -3px; }
  .soon .icon { color: var(--s3); }
  .list { height: 100%; padding: 8px 12px; display: flex; flex-direction: column; justify-content: space-evenly; }
  .list .label { align-self: center; }
  .roll { font-size: 15px; font-weight: 650; color: var(--tx); }
  .wall { width: 100%; height: 100%; position: relative; display: block; }
  .wall img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .desktop > svg { position: absolute; inset: 8px; width: calc(100% - 16px); height: calc(100% - 16px); }
  .desktop rect { fill: var(--s3); }
  .wall span {
    max-width: calc(100% - 14px); overflow: hidden; white-space: nowrap; text-overflow: ellipsis;
    position: absolute; right: 7px; bottom: 7px; padding: 3px 7px; border-radius: 6px; background: color-mix(in srgb, var(--bg) 75%, transparent);
    font-size: 11px; font-variant-numeric: tabular-nums;
  }
  .bad .icon, .bad .label { color: var(--bad); }
  .idle { opacity: 0.45; }
  /* App running or second action ready. */
  .on::after { content: ''; position: absolute; top: 8px; right: 8px; width: 6px; height: 6px; border-radius: 50%; background: var(--gold); }
  .badge {
    position: absolute; top: 6px; right: 6px; min-width: 20px; padding: 2px 5px; border-radius: 10px;
    background: var(--s3); font-size: 11px; font-weight: 600; font-variant-numeric: tabular-nums;
  }
  .pad { width: 100%; height: 100%; padding: 8px 12px; display: flex; gap: 14px; container-type: size; text-align: left; }
  .month { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .soon-list { display: none; flex: 1; min-width: 0; overflow: hidden; }
  /* The appointments only where the month stays readable. */
  @container (min-width: 340px) and (min-aspect-ratio: 3 / 2) { .soon-list { display: block; } }
</style>
