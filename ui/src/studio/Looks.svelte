<!-- How the chosen widget looks. What is being dragged is shown at once, and saved when it's let go. -->
<script lang="ts">
  import { onMount } from 'svelte'
  import { forWidgets } from '../theme.svelte'
  import { tr } from '../tr'
  import { fills, full, paint, READY, STYLES, type Look } from '../widgets/look'
  import type { Widget } from '../widgets/widgets'
  import { api } from './store.svelte'

  /** `onset`: `done` is false while still choosing. `onall`: every widget like this one. */
  let { widget, onset, onall }: { widget: Widget; onset: (some: Partial<Look> | null, done: boolean) => void; onall: () => void } = $props()
  const look = $derived(full(widget, forWidgets()))
  const styles = $derived(STYLES[widget.kind] ?? [])
  const wave = $derived(widget.kind === 'sound' || widget.kind === 'voice')
  const names: Record<string, string> = {
    big: tr('Simple'), side: tr('In a row'), stack: tr('Stacked'), day: tr('Day first'), analog: tr('With hands'),
    bars: tr('Bars'), rise: tr('From the edge'), blocks: tr('Blocks'), line: tr('Line'), ring: tr('Ring'), rings: tr('Rings'), numbers: tr('Numbers'), lines: tr('Many lines'), one: tr('One line'),
    now: tr('Now#weather'), hours: tr('Next hours'), days: tr('Next days'), card: tr('Cover on the side'), cover: tr('Large cover'), text: tr('Only words'),
    clean: tr('Clean'), night: tr('Night'), paper: tr('Light'), glass: tr('Glass'), neon: tr('Neon'), sunset: tr('Sunset'), terminal: tr('Terminal'), sticky: tr('Sticky note'),
  }
  let fonts = $state<string[]>([])
  onMount(() => void api<string[]>('fonts').then((all) => (fonts = all)).catch(() => {}))
  const listed = $derived(look.font && !fonts.includes(look.font) ? [look.font, ...fonts] : fonts)

  const now = $derived(JSON.stringify(paint(look)))
</script>

{#snippet slide(key: 'weight' | 'size' | 'spacing' | 'fill' | 'round' | 'border' | 'opacity' | 'bars' | 'thick' | 'gain', name: string, min: number, max: number, step: number, unit = '')}
  <label class="slide"><span>{name}<output>{look[key]}{unit}</output></span>
    <input type="range" {min} {max} {step} value={look[key]} oninput={(e) => onset({ [key]: +e.currentTarget.value }, false)} onchange={(e) => onset({ [key]: +e.currentTarget.value }, true)} /></label>
{/snippet}
{#snippet color(key: 'color' | 'accent' | 'second' | 'back', name: string)}
  <label class="line"><span>{name}</span>
    <input type="color" value={(look[key] || look.accent).toLowerCase()} oninput={(e) => onset({ [key]: e.currentTarget.value }, false)} onchange={(e) => onset({ [key]: e.currentTarget.value }, true)} /></label>
{/snippet}
{#snippet choice(key: 'seconds' | 'twelve' | 'date', name: string)}
  <label class="line"><span>{name}</span><input class="sw" type="checkbox" role="switch" checked={look[key]} onchange={(e) => onset({ [key]: e.currentTarget.checked }, true)} /></label>
{/snippet}

<h2>{tr('Ready looks')}</h2>
<div class="ready">
  {#each Object.entries(READY) as [name, p] (name)}
    <button aria-pressed={now === JSON.stringify(p)} onclick={() => onset({ ...p }, true)}>
      <span style:background="color-mix(in srgb, {p.back} {p.fill}%, #43566d)" style:color={p.color} style:font-family={`"${p.font}"`} style:font-weight={p.weight} style:border-radius="{p.round / 3}px"
        style:box-shadow={p.border ? `inset 0 0 0 1px color-mix(in srgb, ${p.accent} 60%, transparent)` : null}>12<i style:background="linear-gradient(90deg, {p.accent}, {p.second || p.accent})"></i></span>
      {names[name]}
    </button>
  {/each}
</div>

{#if styles.length}
  <h2>{tr('Drawing')}</h2>
  <div class="styles">{#each styles as style (style)}<button aria-pressed={look.style === style} onclick={() => onset({ style }, true)}>{names[style]}</button>{/each}</div>
{/if}
{#if widget.kind === 'clock'}
  {@render choice('date', look.style === 'day' ? tr('Day and month') : tr('Date'))}
  {@render choice('seconds', tr('Seconds'))}
  {#if look.style !== 'analog'}{@render choice('twelve', tr('12 hours, AM and PM'))}{/if}
{/if}

{#if wave}
  <h2>{tr('Wave')}</h2>
  {@render slide('bars', look.style === 'line' ? tr('Detail') : tr('How close together'), 6, 48, 1)}
  {@render slide('thick', tr('Thickness'), 10, 100, 5, '%')}
  {@render slide('gain', tr('Height'), 25, 300, 5, '%')}
  <!-- The bars grow both ways: there's nothing to turn over. -->
  {#if look.style !== 'bars'}
    <div class="line"><span>{tr('Starts from')}</span><div class="row" role="group" aria-label={tr('Starts from')}>
      {#each [[false, tr('Bottom')], [true, tr('Top')]] as const as [flip, name] (flip)}
        <button aria-pressed={look.flip === flip} onclick={() => onset({ flip }, true)}>{name}</button>
      {/each}
    </div></div>
  {/if}
{:else}
  <h2>{tr('Text')}</h2>
  <label class="slide"><span>{tr('Font')}</span>
    <select value={look.font} style:font-family={`"${look.font}"`} onchange={(e) => onset({ font: e.currentTarget.value }, true)}>
      {#each listed as font (font)}<option value={font} style:font-family={`"${font}"`}>{font}</option>{/each}
    </select></label>
  {#if fills(widget.kind, look.style)}{@render slide('size', tr('Size'), 20, 100, 5, '%')}{:else}{@render slide('size', tr('Size'), 60, 300, 5, '%')}{/if}
  {@render slide('weight', tr('Thickness'), 100, 900, 100)}
  {@render slide('spacing', tr('Space between letters'), -10, 50, 1)}
  {#if widget.kind !== 'stats' || look.style !== 'bars'}
    <div class="line"><span>{tr('Alignment')}</span><div class="row" role="group" aria-label={tr('Alignment')}>
      {#each [['left', tr('Left')], ['center', tr('Center')], ['right', tr('Right')]] as const as [align, name] (align)}
        <button aria-pressed={look.align === align} aria-label={name} title={name} onclick={() => onset({ align }, true)}><i class="fa-solid fa-align-{align}"></i></button>
      {/each}
    </div></div>
  {/if}
{/if}

<h2>{tr('Colors')}</h2>
{#if !wave}{@render color('color', tr('Text'))}{/if}
{#if widget.kind !== 'note' && widget.kind !== 'agenda'}
  <label class="line"><span>{tr('Colors of the music')}</span><input class="sw" type="checkbox" role="switch" checked={look.tint} onchange={(e) => onset({ tint: e.currentTarget.checked }, true)} /></label>
  {@render color('accent', look.tint ? tr('Without music') : wave ? tr('Wave') : tr('Accent'))}
  <label class="line"><span>{tr('Fades to another color')}</span><input class="sw" type="checkbox" role="switch" checked={!!look.second} onchange={(e) => onset({ second: e.currentTarget.checked ? '#6fb4f8' : '' }, true)} /></label>
  {#if look.second}{@render color('second', tr('Second color'))}{/if}
{/if}

<h2>{tr('Background#widget')}</h2>
{@render slide('fill', tr('How much it covers'), 0, 100, 1, '%')}
{#if look.fill}{@render color('back', tr('Color'))}{/if}
{@render slide('border', tr('Border'), 0, 10, 1)}
{#if look.fill || look.border}{@render slide('round', tr('Rounded corners'), 0, 100, 1)}{/if}

<h2>{tr('Effects')}</h2>
<label class="line"><span>{tr('Shadow')}</span>
  <select value={look.shadow} onchange={(e) => onset({ shadow: e.currentTarget.value as Look['shadow'] }, true)}>
    <option value="none">{tr('None')}</option><option value="soft">{tr('Soft')}</option><option value="glow">{tr('Glow')}</option>
  </select></label>
{@render slide('opacity', tr('Visibility'), 10, 100, 5, '%')}

<div class="end">
  <button onclick={onall}><i class="fa-solid fa-paint-roller"></i> {tr('All the widgets like this')}</button>
  <button class="quiet" onclick={() => onset(null, true)}>{tr('As it was at the start')}</button>
</div>

<style>
  h2 { margin-top: 10px; }
  .ready { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; }
  .ready button { height: auto; padding: 5px 2px 6px; display: grid; gap: 5px; justify-items: center; font-size: 11.5px; background: none; }
  .ready span { position: relative; width: 100%; height: 40px; display: grid; place-items: center; font-size: 17px; line-height: 1; }
  .ready i { position: absolute; left: 30%; right: 30%; bottom: 6px; height: 2px; border-radius: 1px; }
  .styles { display: flex; flex-wrap: wrap; gap: 6px; }
  .styles button { padding: 0 11px; }
  [aria-pressed='true'] { outline: 2px solid var(--gold); outline-offset: -2px; }
  .line { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 34px; }
  .line :is(input, select, .row) { flex: none; width: auto; }
  .line input[type='color'] { width: 52px; }
  .line .row button { padding: 0 11px; }
  .slide { display: grid; gap: 3px; }
  .slide span { display: flex; justify-content: space-between; }
  .slide :is(input, select) { width: 100%; }
  .slide input { height: 22px; }
  output { color: var(--dim); font-variant-numeric: tabular-nums; }
  .end { display: grid; gap: 6px; margin-top: 12px; }
</style>
