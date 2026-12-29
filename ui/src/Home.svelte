<script lang="ts">
  import { tr } from './tr'
  // The controls of an item of the home. Home Assistant decides what is there.
  import Icon from './Icon.svelte'
  import { control, openPanel, pc, type Control } from './link.svelte'
  import Slide from './Slide.svelte'

  const panel = $derived(pc.panel?.entity === pc.panelFor ? pc.panel : null)
  let sure = $state('')
  let timer = 0
  /** The PC doesn't take two taps in a hurry for a yes. */
  let since = 0
  const hasty = () => Date.now() - since < 450
  function press(c: Control, value: string) {
    const id = `${c.key}/${value}`
    if (panel?.risky && sure !== id) {
      sure = id
      since = Date.now()
      clearTimeout(timer)
      timer = window.setTimeout(() => (sure = ''), 3000)
      return control(c.key, value, true)
    }
    if (panel?.risky && hasty()) return
    control(c.key, value, true)
    sure = ''
  }
  /** The position of a gate: choose first, then confirm. */
  let chosen = $state<{ key: string; v: number; text: string } | null>(null)
  function slide(c: { key: string; unit: string }, v: number, end: boolean) {
    if (!panel?.risky) return control(c.key, v, end)
    clearTimeout(timer)
    chosen = end ? { key: c.key, v, text: `${v}${c.unit}` } : null
    if (!end) return
    since = Date.now()
    timer = window.setTimeout(() => (chosen = null), 3000)
    // The PC takes note of the request: it moves only if the same one arrives a second time.
    control(c.key, v, true)
  }
  function accept() {
    if (hasty()) return
    if (chosen) control(chosen.key, chosen.v, true)
    chosen = null
  }

  const swatches = [[255, 0, 0], [255, 110, 0], [255, 200, 0], [0, 255, 0], [0, 255, 200], [0, 140, 255], [0, 0, 255], [160, 32, 240], [255, 0, 160]]
  /** Full hue, from 0 to 360. */
  function rgb(h: number) {
    const f = (n: number) => {
      const k = (n + h / 60) % 6
      return Math.round(255 * (1 - Math.max(0, Math.min(k, 4 - k, 1))))
    }
    return [f(5), f(3), f(1)]
  }
  function hue(c: number[] | null) {
    if (!c) return null
    const [r, g, b] = c
    const max = Math.max(r, g, b)
    const d = max - Math.min(r, g, b)
    if (!d) return null
    const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4
    return Math.round((h * 60 + 360) % 360)
  }
</script>

<div class="panel" role="dialog" aria-label={panel?.name ?? tr('Controls')}>
  <header>
    <button onclick={() => openPanel(null)}><i class="fa-solid fa-chevron-left"></i> {panel?.name ?? tr('One moment…')}</button>
    <span>{panel?.text ?? ''}</span>
  </header>
  <div class="body">
    {#each panel?.controls ?? [] as c (c.key)}
      <section class={c.kind}>
        {#if c.kind === 'slider'}
          <Slide
            label={c.label} value={c.value} min={c.min} max={c.max} step={c.step} unit={c.unit} look={c.key === 'warmth' ? 'warm' : ''}
            onslide={(v, end) => slide(c, v, end)}
          />
          {#if chosen?.key === c.key}<div class="keys sure"><button class="bad" onclick={accept}>{tr('Confirm:')} {chosen.text}</button></div>{/if}
        {:else if c.kind === 'buttons'}
          <div class="keys">
            {#each c.options as o (o.value)}
              <button class={{ on: o.on, bad: sure === `${c.key}/${o.value}` }} onclick={() => press(c, o.value)}>
                {#if o.icon}<Icon icon={o.icon} />{/if}{sure === `${c.key}/${o.value}` ? tr('Tap again') : o.label}
              </button>
            {/each}
          </div>
        {:else if c.kind === 'choice'}
          {#if c.label}<span class="name">{c.label}</span>{/if}
          <div class="chips">
            {#each c.options as o (o.value)}<button class={{ on: o.value === c.value }} onclick={() => press(c, o.value)}>{o.label}</button>{/each}
          </div>
        {:else}
          <Slide label={c.label} value={hue(c.value)} min={0} max={360} step={1} unit="" look="hue" onslide={(v, end) => control(c.key, rgb(v), end)} />
          <div class="swatches">
            {#each swatches as s, n (n)}<button style:background="rgb({s.join(' ')})" onclick={() => control(c.key, s, true)} aria-label={tr('Color {0}', n + 1)}></button>{/each}
          </div>
        {/if}
      </section>
    {:else}
      <p role="status">{panel ? tr('Not responding right now.') : tr('One moment…')}</p>
    {/each}
  </div>
</div>

<style>
  .panel { position: fixed; inset: 0; background: var(--page); display: flex; flex-direction: column; z-index: 5; }
  header { height: var(--bar); flex: none; display: flex; align-items: center; gap: 12px; padding: 0 8px; }
  header button { padding: 0 12px; height: 100%; color: var(--gold); font-weight: 600; }
  header span { color: var(--dim); }
  .body {
    flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; padding: 4px 14px 14px;
    display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 14px 18px; align-content: start;
  }
  p { color: var(--dim); }
  .keys { display: flex; gap: 8px; height: 100%; align-items: end; }
  .keys button { flex: 1; min-height: 52px; border-radius: 12px; background: var(--s1); display: flex; align-items: center; justify-content: center; gap: 9px; font-weight: 500; }
  .keys button:active, .chips button:active { background: var(--s3); }
  .on, .keys .on { color: var(--gold); }
  .keys .bad { color: var(--bad); }
  .sure { height: auto; margin-top: 8px; }
  .choice { grid-column: 1 / -1; }
  .name { display: block; font-size: 13px; color: var(--dim); margin-bottom: 6px; }
  .chips { display: flex; flex-wrap: wrap; gap: 8px; }
  .chips button { min-height: 40px; padding: 0 14px; border-radius: 10px; background: var(--s1); }
  .swatches { display: flex; gap: 8px; margin-top: 8px; }
  .swatches button { flex: 1; height: 34px; border-radius: 9px; }
</style>
