<!-- One widget, as big as its place. The same on the desktop and in the Studio. -->
<script lang="ts">
  import { coming } from '../agenda'
  import { clock } from '../clock.svelte'
  import Events from '../Events.svelte'
  import { pc } from '../link.svelte'
  import { forWidgets } from '../theme.svelte'
  import { tr } from '../tr'
  import Bars from './Bars.svelte'
  import Clock from './Clock.svelte'
  import { ground } from './ground.svelte'
  import { full, tinted } from './look'
  import Music from './Music.svelte'
  import Note from './Note.svelte'
  import Sky from './Sky.svelte'
  import Stats from './Stats.svelte'
  import type { Widget } from './widgets'
  import Words from '../Words.svelte'

  /** `sample`: only to look at, in the Studio. */
  let { widget, sample = false }: { widget: Widget; sample?: boolean } = $props()
  const look = $derived(tinted(full(widget, forWidgets()), pc.media))
  const events = $derived(widget.kind === 'agenda' ? coming(pc.events, clock.now).slice(0, 12) : [])
</script>

<div class={['widget', widget.kind, look.shadow, { bare: !look.fill && !look.border }]}
  style:--tx={look.color} style:--accent={look.accent} style:--second={look.second || look.accent} style:--back={look.back} style:--fill="{look.fill}%"
  style:--weight={look.weight} style:font-family={look.font ? `"${look.font}", "Segoe UI Variable Display", "Segoe UI", sans-serif` : null}
  style:letter-spacing={look.spacing ? `${look.spacing / 100}em` : null} style:text-align={look.align}
  style:border-radius="{look.round}px" style:border-width="{look.border}px" style:opacity={look.opacity / 100}>
  {#if widget.kind === 'clock'}<Clock {look} />
  {:else if widget.kind === 'note'}
    <Note id={widget.id} text={widget.text} size={(15 * look.size) / 100} {sample} />
  {:else if widget.kind === 'sound' || widget.kind === 'voice'}<Bars wave={widget.kind} {look} {sample} elsewhere={!sample && ground.drawn.includes(widget.id)} />
  {:else if widget.kind === 'stats'}<Stats {look} {sample} />
  {:else if widget.kind === 'weather'}<Sky {look} {sample} />
  {:else if widget.kind === 'media'}<Music {look} {sample} />
  {:else if widget.kind === 'lyrics'}<div class="lyrics" style:font-size="{(22 * look.size) / 100}px"><Words {sample} one={look.style === 'one'} /></div>
  {:else if widget.kind === 'agenda'}
    <div class="events" style:zoom={look.size / 100}>{#if events.length}<Events {events} opens={!sample} />{:else}<p>{tr('Nothing planned')}</p>{/if}</div>
  {/if}
</div>

<style>
  .widget {
    --fade: linear-gradient(90deg, var(--accent), var(--second));
    --dim: color-mix(in srgb, var(--tx) 68%, transparent);
    --s2: color-mix(in srgb, var(--tx) 14%, transparent);
    container: widget / size;
    width: 100%; height: 100%; padding: 14px 18px; overflow: hidden; color: var(--tx); font-size: 14px; font-weight: var(--weight);
    border: 0 solid color-mix(in srgb, var(--accent) 50%, transparent); background: color-mix(in srgb, var(--back) var(--fill), transparent); background-clip: padding-box;
  }
  /* Straight on the wallpaper, whatever its color. */
  .bare { padding: 4px; }
  .soft { text-shadow: 0 0 0.2em rgb(0 0 0 / 0.35), 0 0.03em 0.12em rgb(0 0 0 / 0.45); }
  .soft :global(:is(canvas, svg)) { filter: drop-shadow(0 1px 4px rgb(0 0 0 / 0.45)); }
  .glow { text-shadow: 0 0 0.5em color-mix(in srgb, var(--accent) 75%, transparent); }
  .glow :global(:is(canvas, svg)) { filter: drop-shadow(0 0 6px var(--accent)); }
  .lyrics { height: 100%; --sung: var(--accent); }
  .events { height: 100%; overflow-y: auto; scrollbar-width: none; }
  .events p { color: var(--dim); }
</style>
