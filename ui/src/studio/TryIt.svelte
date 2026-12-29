<script lang="ts">
  import { tr } from '../tr'
  import { studio, type Btn } from './store.svelte'
  import { keyOf, start, stop, trial, type Touch } from './trial.svelte'

  let { target }: { target: Btn } = $props()
  const mine = $derived(trial.key === keyOf(studio.selected))
  const now = $derived(mine ? trial.now : 'idle')
  const plain = $derived(target.elementType === 'button')
  const others = $derived<[Touch, string][]>([
    ...(plain && target.holdAction ? [['hold', tr('Hold')] as [Touch, string]] : plain && target.processName ? [['hold', tr('Close the app')] as [Touch, string]] : []),
    ...(plain && target.altAction ? [['second', tr('Second tap')] as [Touch, string]] : []),
  ])
</script>

<div class="try">
  {#if now === 'confirm'}
    <p role="alert">{tr('This really runs, on this PC. Do you want to run it?')}</p>
    <div class="row"><button class="main" onclick={() => start(trial.touch, true)}>{tr('Run')}</button><button onclick={stop}>{tr('Cancel')}</button></div>
  {:else if now === 'count'}
    <p role="status">{tr('Switch to the window that should get the keys: starting in')} {trial.left}…</p>
    <button onclick={stop}>{tr('Cancel')}</button>
  {:else}
    <button class="full" disabled={now === 'busy'} onclick={() => start('tap')}><i class="fa-solid fa-play"></i> {now === 'busy' ? tr('Running…') : tr('Test')}</button>
    {#if others.length}
      <div class="row">{#each others as [touch, name] (touch)}<button class="grow" disabled={now === 'busy'} onclick={() => start(touch)}>{name}</button>{/each}</div>
    {/if}
    {#if mine && trial.text}<p class={trial.good ? 'fine' : 'why'} role="status">{trial.text}</p>{/if}
  {/if}
</div>

<style>
  .try { display: grid; gap: 8px; }
  .try .grow { padding: 0 6px; font-size: 13px; }
  i { color: var(--gold); margin-right: 4px; }
  .fine { color: var(--good); }
  .why { color: var(--gold); }
</style>
