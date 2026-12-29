<!-- The phone as touchpad and keyboard of the PC. -->
<script lang="ts">
  import { send } from './link.svelte'
  import { pad } from './pad.svelte'
  import { change, gain, MARK, pieces, whole } from './touch'
  import { tr } from './tr'

  type Side = 'left' | 'right'
  type Spot = { x: number; y: number; at: number }
  const fingers = new Map<number, Spot>()
  /** Where the PC has yet to go. */
  let [mx, my, rx, ry] = [0, 0, 0, 0]
  let frame = 0
  /** This touch: how far it went, since when, and with how many fingers at most. */
  let [far, since, most] = [0, 0, 0]
  let lastTap = 0
  let dragging = $state(false)
  let typing = $state(false)
  let field = $state<HTMLInputElement>()
  let old = MARK

  function flush() {
    frame = 0
    let x: number, y: number
    ;[[x, mx], [y, my]] = [whole(mx), whole(my)]
    if (x || y) send({ t: 'point', x, y })
    ;[[x, rx], [y, ry]] = [whole(rx), whole(ry)]
    if (x || y) send({ t: 'roll', x, y })
  }
  const later = () => (frame ||= requestAnimationFrame(flush))
  function click(side: Side) {
    navigator.vibrate?.(12)
    send({ t: 'click', side })
  }

  function down(e: PointerEvent) {
    e.preventDefault()
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    if (!fingers.size) {
      ;[far, since, most] = [0, e.timeStamp, 0]
      // A tap, and then the finger stays: it carries something.
      if (e.timeStamp - lastTap < 260) {
        dragging = true
        navigator.vibrate?.(20)
        send({ t: 'click', side: 'left', down: true })
      }
    }
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY, at: e.timeStamp })
    most = Math.max(most, fingers.size)
  }
  function move(e: PointerEvent) {
    const was = fingers.get(e.pointerId)
    if (!was) return
    const [dx, dy, ms] = [e.clientX - was.x, e.clientY - was.y, e.timeStamp - was.at]
    const step = Math.hypot(dx, dy)
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY, at: e.timeStamp })
    far += step
    // A tap is never perfectly still.
    if (far < 6 && !dragging) return
    if (fingers.size > 1) {
      // The page follows the fingers, as on a phone.
      rx -= (dx / fingers.size) * 3
      ry -= (dy / fingers.size) * 3
    } else if (most === 1) {
      const k = gain(step, ms)
      mx += dx * k
      my += dy * k
    }
    later()
  }
  function up(e: PointerEvent) {
    if (!fingers.delete(e.pointerId) || fingers.size) return
    const tap = e.type === 'pointerup' && far < 10 && e.timeStamp - since < 300
    if (dragging) {
      flush()
      dragging = false
      send({ t: 'click', side: 'left', down: false })
      // Two quick taps: a double click.
      if (tap) click('left')
      lastTap = 0
    } else if (tap) {
      click(most > 1 ? 'right' : 'left')
      lastTap = most > 1 ? 0 : e.timeStamp
    }
  }

  let held: Side | '' = ''
  function press(side: Side, e: PointerEvent) {
    e.preventDefault()
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    held = side
    navigator.vibrate?.(12)
    send({ t: 'click', side, down: true })
  }
  function release() {
    if (held) send({ t: 'click', side: held, down: false })
    held = ''
  }

  const key = (keys: string) => {
    navigator.vibrate?.(8)
    send({ t: 'keys', keys })
  }
  function write() {
    const now = field!.value
    const { back, text } = change(old, now)
    if (back) send({ t: 'keys', keys: Array(Math.min(back, 100)).fill('backspace').join(',') })
    for (const text_ of pieces(text)) send({ t: 'letters', text: text_ })
    old = now
    // Changed only when it must: the keyboard of the phone loses its place.
    if (!now.startsWith(MARK) || now.length > 200) clean()
  }
  function clean() {
    old = MARK
    field!.value = MARK
    field!.setSelectionRange(1, 1)
  }
  function hit(e: KeyboardEvent) {
    e.stopPropagation()
    if (e.key !== 'Enter' || e.isComposing) return
    e.preventDefault()
    key('enter')
    clean()
  }
  function keyboard() {
    if (typing) return field?.blur()
    clean()
    typing = true
    field!.focus()
  }
  function close() {
    release()
    if (dragging) send({ t: 'click', side: 'left', down: false })
    pad.open = false
  }
  const keys: [string, string, string][] = [
    ['esc', 'Esc', ''], ['tab', 'Tab', ''], ['enter', tr('Enter'), 'fa-arrow-turn-down fa-rotate-90'], ['backspace', tr('Delete'), 'fa-delete-left'],
    ['left', tr('Left'), 'fa-arrow-left'], ['up', tr('Up'), 'fa-arrow-up'], ['down', tr('Down'), 'fa-arrow-down'], ['right', tr('Right'), 'fa-arrow-right'],
    ['ctrl+c', tr('Copy'), 'fa-copy'], ['ctrl+v', tr('Paste'), 'fa-paste'],
  ]
</script>

<div class={['pad', { typing }]} role="dialog" aria-label="Touchpad">
  <header>
    <button onclick={close}><i class="fa-solid fa-chevron-left"></i> Touchpad</button>
    <input
      bind:this={field} class={{ typing }} type="text" autocapitalize="off" autocomplete="off" spellcheck="false" aria-label={tr('What you write goes to the PC')}
      oninput={write} onkeydown={hit} onfocus={() => (typing = true)} onblur={() => (typing = false)}
    />
    <!-- Without this the field would lose the keyboard before the click. -->
    <button class={{ on: typing }} onpointerdown={(e) => e.preventDefault()} onclick={keyboard}><i class="fa-solid fa-keyboard"></i> {tr('Keyboard')}</button>
  </header>
  <div class="keys">
    {#each keys as [press, name, icon] (press)}
      <button aria-label={name} onpointerdown={(e) => e.preventDefault()} onclick={() => key(press)}>{#if icon}<i class="fa-solid {icon}"></i>{:else}{name}{/if}</button>
    {/each}
  </div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class={['glass', { dragging }]} onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}>
    <p>{tr('One finger moves, two scroll. Tap to click, with two fingers for the right button. Tap twice and hold to drag.')}</p>
  </div>
  <footer>
    <button aria-label={tr('Left button')} onpointerdown={(e) => press('left', e)} onpointerup={release} onpointercancel={release}></button>
    <button aria-label={tr('Right button')} onpointerdown={(e) => press('right', e)} onpointerup={release} onpointercancel={release}></button>
  </footer>
</div>

<style>
  .pad { position: fixed; inset: 0; z-index: 6; display: flex; flex-direction: column; gap: 8px; padding: 0 14px 12px; background: var(--page); touch-action: none; user-select: none; }
  header { display: flex; align-items: center; gap: 12px; height: var(--bar); flex: none; }
  header button { height: var(--bar); padding: 0 12px; font-weight: 600; color: var(--dim); }
  header button:first-child { padding-left: 6px; color: var(--gold); }
  .on { color: var(--gold); }
  input { flex: 1; min-width: 0; height: 32px; padding: 0 12px; border: 0; border-radius: 8px; background: var(--s2); color: var(--tx); font: inherit; opacity: 0; pointer-events: none; }
  input.typing { opacity: 1; pointer-events: auto; }
  .keys { display: grid; grid-template-columns: repeat(10, 1fr); gap: 6px; flex: none; }
  .keys button { height: 40px; border-radius: 9px; background: var(--s2); font-weight: 500; }
  .keys button:active, footer button:active { background: var(--s3); }
  .glass { flex: 1; min-height: 0; display: grid; place-items: center; border-radius: 16px; background: var(--s1); border: 1px solid var(--s3); touch-action: none; }
  .glass.dragging { border-color: var(--gold); }
  .glass p { max-width: 460px; padding: 0 20px; text-align: center; line-height: 1.5; font-size: 13px; color: var(--dim); opacity: 0.7; pointer-events: none; }
  footer { display: grid; grid-template-columns: 2fr 1fr; gap: 8px; height: 52px; flex: none; }
  footer button { border-radius: 12px; background: var(--s2); touch-action: none; }
  /* The keyboard of the phone covers the rest. */
  .pad.typing :is(.glass, footer) { display: none; }
</style>
