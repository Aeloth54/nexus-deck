<script lang="ts">
  import { tr } from '../tr'
  import type { Snippet } from 'svelte'

  let { title, onclose, children, small = false }: { title: string; onclose: () => void; children: Snippet; small?: boolean } = $props()
  let dialog: HTMLDialogElement
  $effect(() => dialog.showModal())
</script>

<dialog class={{ small }} bind:this={dialog} {onclose} aria-label={title} onpointerdown={(e) => e.target === dialog && dialog.close()}>
  <div class="box">
    <header><h2>{title}</h2><button class="quiet" onclick={() => dialog.close()} aria-label={tr('Close')}><i class="fa-solid fa-xmark"></i></button></header>
    {@render children()}
  </div>
</dialog>

<style>
  dialog { margin: auto; padding: 0; border: 0; border-radius: 14px; background: var(--sheet); color: var(--tx); width: min(680px, 92vw); height: min(600px, 88vh); }
  .small { width: min(460px, 92vw); height: fit-content; max-height: 88vh; }
  dialog::backdrop { background: rgb(0 0 0 / 0.6); }
  .box { height: 100%; padding: 16px 18px; display: flex; flex-direction: column; gap: 12px; }
  header { display: flex; align-items: center; justify-content: space-between; }
</style>
