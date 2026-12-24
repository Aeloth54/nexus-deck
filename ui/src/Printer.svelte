<script lang="ts">
  import Icon from './Icon.svelte'
  import { pc, type Item, type PrinterState } from './link.svelte'
  import { tr } from './tr'

  let { item }: { item: Item } = $props()
  const p = $derived(pc.printers[item.target ?? ''])
  const words: Record<PrinterState['phase'], string> = {
    off: tr('Off#printer'), denied: tr('Access denied'), starting: tr('Starting'), idle: tr('Ready#printer'), printing: tr('Printing'),
    paused: tr('Paused'), done: tr('Finished'), cancelled: tr('Cancelled'), failed: tr('Stopped by an error'),
  }
  const left = $derived.by(() => {
    if (p?.left == null) return ''
    const [h, m] = [Math.floor(p.left / 60), p.left % 60]
    return tr('{0} left', h ? `${h} h ${m} min` : `${m} min`)
  })
  const state = $derived(!item.target ? tr('No printer chosen') : p ? words[p.phase] : '–')
</script>

<div class={['printer', p?.phase, { tall: item.h > 1 }]}>
  <header>
    <span class="icon"><Icon icon={item.icon} /></span>
    <span class="name">{item.name}</span>
    {#if p?.percent != null}<b>{p.percent}%</b>{/if}
  </header>
  {#if item.h > 1 && p?.file}<span class="file">{p.file}</span>{/if}
  {#if p?.percent != null}<span class="bar"><i style:transform="scaleX({p.percent / 100})"></i></span>{/if}
  <footer><span class="state">{state}</span><span>{left}</span></footer>
</div>

<style>
  .printer { height: 100%; padding: 8px 12px; display: flex; flex-direction: column; justify-content: space-evenly; font-size: 12.5px; }
  header, footer { display: flex; align-items: center; gap: 7px; }
  .icon { font-size: 15px; color: var(--c, var(--blue)); }
  .name, .file { flex: 1; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .file { flex: none; }
  b { font-size: 15px; font-variant-numeric: tabular-nums; }
  .tall b { font-size: 24px; }
  .bar { height: 4px; border-radius: 2px; background: var(--s3); overflow: hidden; flex: none; }
  .bar i { display: block; height: 100%; background: var(--blue); transform-origin: 0 0; }
  footer { justify-content: space-between; font-size: 11px; color: var(--dim); white-space: nowrap; }
  .state { flex: none; }
  .state + span { overflow: hidden; text-overflow: ellipsis; }
  .printing .state, .done .state { color: var(--tx); }
  .paused .state { color: var(--gold); }
  .paused .bar i { background: var(--gold); }
  .failed .state, .denied .state { color: var(--bad); }
  .off { opacity: 0.5; }
</style>
