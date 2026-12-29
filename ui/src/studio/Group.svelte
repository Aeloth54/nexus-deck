<script lang="ts">
  import { tr } from '../tr'
  import { count, folder, send } from './several.svelte'
  import { commit, grid, remove, pageNames, studio, type Btn } from './store.svelte'

  const all = $derived(studio.picked.map((i) => grid()?.buttons[i]).filter((b): b is Btn => !!b))
  /** Only these have an icon and a label to change. */
  const plain = $derived(all.filter((b) => ['button', 'folder', 'audio_output', 'audio_input', 'ask', 'dictate', 'touchpad'].includes(b.elementType)))
  const pages = $derived(pageNames().filter((p) => p !== studio.page || studio.folder !== null))
  const colors = ['#6fb4f8', '#dcb868', '#6fcf97', '#ec7f78', '#b99cf5']

  function set(key: string, value: unknown) {
    for (const b of plain) b[key] = value
    commit()
  }
  function to(e: Event & { currentTarget: HTMLSelectElement }, move: boolean) {
    const page = e.currentTarget.value
    e.currentTarget.value = ''
    if (page) send(page, move)
  }
</script>

<div class="fields">
  <h2>{count(all.length)} {tr('selected')}</h2>
  {#if pages.length}
    <label for="moveto">{tr('Move to')}</label>
    <select id="moveto" onchange={(e) => to(e, true)}><option value="">{tr('Choose the page…')}</option>{#each pages as p (p)}<option>{p}</option>{/each}</select>
    <label for="copyto">{tr('Copy to')}</label>
    <select id="copyto" onchange={(e) => to(e, false)}><option value="">{tr('Choose the page…')}</option>{#each pages as p (p)}<option>{p}</option>{/each}</select>
  {/if}
  {#if studio.folder === null && !all.some((b) => b.folder)}<button class="full" onclick={folder}><i class="fa-solid fa-folder"></i> {tr('Put in a folder')}</button>{/if}
  {#if plain.length}
    <label for="gcolor">{tr('Icon color')}</label>
    <div class="row colors">
      {#each colors as c (c)}<button style:background={c} onclick={() => set('iconColor', c)} aria-label={tr('Color {0}', c)}></button>{/each}
      <input id="gcolor" type="color" value={plain[0].iconColor || '#6fb4f8'} oninput={(e) => set('iconColor', e.currentTarget.value)} />
    </div>
    <label class="check"><input type="checkbox" checked={plain.every((b) => b.showLabel ?? true)} indeterminate={new Set(plain.map((b) => b.showLabel ?? true)).size > 1} onchange={(e) => set('showLabel', e.currentTarget.checked)} /> {tr('Show the labels')}</label>
  {/if}
  <button class="full bad" onclick={() => remove()}><i class="fa-solid fa-trash"></i> {tr('Delete')} {count(all.length)}</button>
  <p>{tr('Drag one to move them all. Ctrl+click adds or removes one.')}</p>
</div>

<style>
  .colors button { width: 28px; height: 28px; padding: 0; border-radius: 50%; }
  .colors button:hover:enabled { filter: brightness(1.15); }
</style>
